//! The vault as the app lists it: light notes, folders and files, with their places on the disk. Read from
//! the index in one go, so a launch does not wait for the files.

use std::{
    collections::HashMap,
    io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use logic::{
    note::{Note, NoteKey},
    path::VaultPath,
};

use super::{Index, NoteRow, State};
use crate::vault::{is_file_shown, is_image};

/// Everything the lists show.
#[derive(Default)]
pub struct Listing {
    /// From the most recently written to the oldest, without their text.
    pub notes: Vec<Note>,
    pub folders: Vec<PathBuf>,
    /// The files the app shows that are not notes.
    pub files: Vec<PathBuf>,
    /// The notes that could not be read (they are in `notes` too, by name), and the folders the last refresh
    /// could not list, with why. `InvalidData`: not text.
    pub unread: Vec<(PathBuf, io::ErrorKind)>,
}

/// A state of the index, as one connection sees it: the same twice, and nothing changed in between, neither
/// here nor through another connection, of this process or of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    renewed: usize,
    others: i64,
    own: u64,
}

impl Version {
    /// What changed since `before`, if anything did, was written by this connection.
    pub fn is_ours_since(&self, before: &Version) -> bool {
        (self.renewed, self.others) == (before.renewed, before.others)
    }
}

/// Why a note in this state has no text; `None` for one that can be opened.
fn why(state: State) -> Option<io::ErrorKind> {
    match state {
        State::Readable | State::TooLarge => None,
        State::NotUtf8 => Some(io::ErrorKind::InvalidData),
        State::Denied => Some(io::ErrorKind::PermissionDenied),
    }
}

impl Index {
    pub fn listing(&self) -> Listing {
        let root = self.vault().root();
        // Folders come before what they hold: each finds its parent as the disk spells it.
        let mut places: HashMap<String, PathBuf> = HashMap::new();
        let named = self.list("SELECT path, disk_name FROM folders ORDER BY path", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        });
        let place = |places: &HashMap<String, PathBuf>, path: &str, name: &str| match path.rsplit_once('/') {
            Some((parent, _)) => places.get(parent).cloned().unwrap_or_else(|| root.join(parent)).join(name),
            None => root.join(name),
        };
        let mut folders = Vec::with_capacity(named.len());
        for (path, name) in named {
            let at = place(&places, &path, &name);
            folders.push(at.clone());
            places.insert(path, at);
        }
        let files = self.files().into_iter().filter(|file| is_file_shown(Path::new(file.path.name())));
        let files = files.map(|file| place(&places, file.path.as_str(), &file.disk_name)).collect();
        let mut links: HashMap<String, Vec<(String, bool)>> = HashMap::new();
        let sql = "SELECT f.path, l.target, l.embed FROM links l JOIN files f ON f.id = l.file ORDER BY l.file, l.ord";
        for (path, target, embed) in self.list(sql, [], |row| Ok((row.get::<_, String>(0)?, row.get(1)?, row.get(2)?)))
        {
            links.entry(path).or_default().push((target, embed));
        }
        let closed = self.report().unreadable.iter();
        let mut unread: Vec<_> = closed.map(|(folder, why)| (self.vault().absolute(folder), *why)).collect();
        let mut notes: Vec<Note> = Vec::new();
        for row in self.notes() {
            let at = place(&places, row.path.as_str(), &row.disk_name);
            unread.extend(why(row.state).map(|why| (at.clone(), why)));
            let written = links.remove(row.path.as_str()).unwrap_or_default();
            notes.push(self.light(row, at, &written));
        }
        notes.sort_by_key(|note| std::cmp::Reverse(note.mtime));
        Listing { notes, folders, files, unread }
    }

    /// One note as `listing` gives it, and why it could not be read, if so.
    pub fn listed_note(&self, path: &VaultPath) -> Option<(Note, Option<io::ErrorKind>)> {
        let row = self.note(path)?;
        let sql =
            "SELECT l.target, l.embed FROM links l JOIN files f ON f.id = l.file WHERE f.path = ?1 ORDER BY l.ord";
        let written = self.list(sql, [path.as_str()], |row| Ok((row.get(0)?, row.get(1)?)));
        let (why, at) = (why(row.state), self.vault().absolute(path));
        Some((self.light(row, at, &written), why))
    }

    /// The state the index is in now.
    pub fn version(&self) -> Version {
        let others = self.db.prepare_cached("PRAGMA data_version").and_then(|mut asked| {
            let mut rows = asked.query([])?;
            rows.next()?.map_or(Ok(0), |row| row.get(0))
        });
        Version { renewed: self.renewed, others: self.answer(others), own: self.db.total_changes() }
    }

    fn light(&self, row: NoteRow, at: PathBuf, written: &[(String, bool)]) -> Note {
        let mut links: Vec<NoteKey> = Vec::new();
        for (target, embed) in written.iter().filter(|(target, _)| !target.is_empty()) {
            // A link with folders counts for the file it reaches, a picture for its name.
            let reached = if target.contains('/') { self.resolve(target, &row.path) } else { None };
            let key = match &reached {
                Some(file) if file.is_note() => NoteKey::of(file.stem()),
                Some(file) => NoteKey::of(file.name()),
                None if *embed && is_image(Path::new(target)) => {
                    NoteKey::of(target.rsplit('/').next().unwrap_or(target))
                }
                None => NoteKey::of(target),
            };
            if !links.contains(&key) {
                links.push(key);
            }
        }
        Note {
            name: at.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default(),
            path: at,
            tags: row.tags.into(),
            links: links.into(),
            aliases: row.aliases.into(),
            mtime: time(row.mtime_ns),
            blank: row.state == State::Readable && row.words == 0,
            body: None,
        }
    }
}

fn time(ns: i64) -> SystemTime {
    let apart = Duration::from_nanos(ns.unsigned_abs());
    if ns < 0 { UNIX_EPOCH - apart } else { UNIX_EPOCH + apart }
}
