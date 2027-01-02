use std::{
    collections::HashMap,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};

use logic::path::VaultPath;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior::Immediate, params};
use sha2::{Digest, Sha256};

use super::{RefreshStats, State, parse, schema, write};
use crate::{
    policy::Verdict,
    stamp::{read_file, text_of},
    vault::in_templates,
    walk::Entry,
};

struct Known {
    disk_name: String,
    note: bool,
    size: i64,
    mtime: i64,
    hash: Option<Vec<u8>>,
    state: State,
}

enum Change {
    Touched,
    Read { state: State, hash: Option<Vec<u8>>, parsed: Box<parse::Parsed>, text: String },
    Gone,
}

pub(super) struct Pass<'a> {
    db: &'a mut Connection,
    files: HashMap<String, Known>,
    folders: HashMap<String, String>,
    pub stats: RefreshStats,
    renamed: bool,
}

impl<'a> Pass<'a> {
    pub fn start(db: &'a mut Connection, top: &VaultPath) -> rusqlite::Result<Pass<'a>> {
        let (at, from, to) = (top.as_str(), format!("{top}/"), format!("{top}0"));
        let part = "(?1 = '' OR path = ?1 OR (path > ?2 AND path < ?3))";
        let files = db
            .prepare(&format!("SELECT path, disk_name, note, size, mtime, hash, state FROM files WHERE {part}"))?
            .query_map(params![at, from, to], |row| {
                let known = Known {
                    disk_name: row.get(1)?,
                    note: row.get(2)?,
                    size: row.get(3)?,
                    mtime: row.get(4)?,
                    hash: row.get(5)?,
                    state: write::state(row.get(6)?),
                };
                Ok((row.get(0)?, known))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let folders = db
            .prepare(&format!("SELECT path, disk_name FROM folders WHERE {part}"))?
            .query_map(params![at, from, to], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Pass { db, files, folders, stats: RefreshStats::default(), renamed: false })
    }

    pub fn take(&mut self, batch: Vec<Entry>) -> rusqlite::Result<()> {
        let mut folders = Vec::new();
        let mut changed = Vec::new();
        for entry in batch {
            if entry.folder {
                if self.folders.remove(entry.path.as_str()).is_none_or(|name| name != entry.disk_name()) {
                    folders.push(entry);
                }
                continue;
            }
            self.stats.scanned += 1;
            let known = self.files.remove(entry.path.as_str());
            if !known.as_ref().is_some_and(|known| known.is(&entry)) {
                changed.push((entry, known));
            }
        }
        if folders.is_empty() && changed.is_empty() {
            return Ok(());
        }
        let found = on_threads(&changed, |(entry, known)| examine(entry, known.as_ref()));
        let write = writing(self.db)?;
        for folder in &folders {
            write::folder(&write, folder)?;
        }
        for ((entry, known), change) in changed.iter().zip(found) {
            match change {
                Change::Touched => write::touch(&write, entry)?,
                Change::Gone => {
                    self.renamed = true;
                    self.stats.removed += u64::from(known.is_some());
                    write::remove(&write, entry.path.as_str())?;
                }
                Change::Read { state, hash, parsed, text } => {
                    self.stats.reparsed += u64::from(entry.path.is_note() && state == State::Readable);
                    let before: Option<i64> = write
                        .query_row("SELECT id FROM files WHERE path = ?1", [entry.path.as_str()], |r| r.get(0))
                        .optional()?;
                    let aliases = before.map(|id| write::aliases(&write, id)).transpose()?;
                    self.renamed |= aliases.is_none_or(|aliases| aliases != parsed.aliases);
                    let template = in_template(&entry.path);
                    write::put(&write, entry, template, state, hash.as_deref(), &parsed, &text)?;
                }
            }
        }
        write.commit()
    }

    pub fn finish(mut self, whole: bool) -> rusqlite::Result<(RefreshStats, bool)> {
        self.stats.removed += self.files.len() as u64;
        self.renamed |= !self.files.is_empty();
        let unmarked = whole && !schema::is_built(self.db)?;
        if unmarked || !self.files.is_empty() || !self.folders.is_empty() {
            let write = writing(self.db)?;
            for path in self.files.keys() {
                write::remove(&write, path)?;
            }
            for path in self.folders.keys() {
                write.prepare_cached("DELETE FROM folders WHERE path = ?1")?.execute([path])?;
            }
            if whole {
                schema::set_built(&write)?;
            }
            write.commit()?;
        }
        Ok((self.stats, self.renamed))
    }
}

fn writing(db: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    db.transaction_with_behavior(Immediate)
}

impl Known {
    fn is(&self, entry: &Entry) -> bool {
        (self.size, self.mtime, self.note) == (entry.size as i64, entry.mtime_ns, entry.path.is_note())
            && self.state != State::Denied
            && (self.state == State::TooLarge) == too_large(entry)
            && self.disk_name == entry.disk_name()
    }
}

fn too_large(entry: &Entry) -> bool {
    entry.path.is_note() && entry.verdict == Verdict::ListOnly
}

fn in_template(path: &VaultPath) -> bool {
    in_templates(Path::new(""), Path::new(path.as_str()))
}

fn examine(entry: &Entry, known: Option<&Known>) -> Change {
    let known = known.filter(|known| known.note == entry.path.is_note());
    let only_named = |state| Change::Read {
        state,
        hash: None,
        parsed: Box::new(parse::Parsed { title: entry.path.stem().to_string(), ..Default::default() }),
        text: String::new(),
    };
    if !entry.path.is_note() || too_large(entry) {
        let state = if entry.path.is_note() { State::TooLarge } else { State::Readable };
        return if known.is_some_and(|known| known.state == state) { Change::Touched } else { only_named(state) };
    }
    let bytes = match read_file(&entry.disk) {
        Ok((bytes, _)) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Change::Gone,
        Err(_) if known.is_some_and(|known| known.state == State::Denied) => return Change::Touched,
        Err(_) => return only_named(State::Denied),
    };
    let hash = Sha256::digest(&bytes)[..16].to_vec();
    if known.is_some_and(|known| known.hash.as_ref() == Some(&hash)) {
        return Change::Touched;
    }
    match text_of(bytes) {
        None => match only_named(State::NotUtf8) {
            Change::Read { state, parsed, text, .. } => Change::Read { state, hash: Some(hash), parsed, text },
            other => other,
        },
        Some(text) => {
            let parsed = Box::new(parse::parse(&text, entry.path.stem(), in_template(&entry.path)));
            Change::Read { state: State::Readable, hash: Some(hash), parsed, text }
        }
    }
}

fn on_threads<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8).min(items.len() / 8);
    if threads < 2 {
        return items.iter().map(work).collect();
    }
    let next = AtomicUsize::new(0);
    let share = || {
        let mut done = Vec::new();
        while let Some((at, item)) =
            Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|at| Some((at, items.get(at)?)))
        {
            done.push((at, work(item)));
        }
        done
    };
    let mut all: Vec<(usize, R)> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(share)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, result)| result).collect()
}
