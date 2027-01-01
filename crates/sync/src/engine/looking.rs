//! What the folder holds now: a file is read again only if it looks different from the last time.

use std::collections::{BTreeSet, HashMap};

use logic::path::VaultPath;

use super::{Engine, Report, Step};
use crate::{
    crypto::seal::Hasher,
    doors::{Folder, Seen},
    error::{FolderError, SyncError},
    model::{Changes, Local, Look},
};

/// A file written less than this before it was read may be written again without looking different: some disks date
/// files to two seconds.
const SETTLED_MS: i64 = 2_500;
/// Rows written down at once: a first look at a large vault that is cut short keeps what it read.
const BATCH: usize = 500;
pub(super) const READ: usize = 256 << 10;

impl Local {
    /// A file with this content, looked at when the clock said `now_ms`.
    pub(super) fn new(look: Look, hash: crate::Hash, now_ms: i64) -> Local {
        Local { look, hash, settled: now_ms - look.mtime_ns / 1_000_000 > SETTLED_MS }
    }
}

impl Engine {
    pub(super) fn look(&mut self, paths: Option<&[VaultPath]>, report: &mut Report) -> Result<(), SyncError> {
        if paths.is_some_and(<[_]>::is_empty) {
            return Ok(());
        }
        (self.tell)(Step::Looking);
        let Seen { files, blind, skipped } = match paths {
            None => self.doors.folder.scan(&self.rules)?,
            Some(paths) => self.doors.folder.look_at(paths, &self.rules)?,
        };
        report.skipped = skipped;
        let there: BTreeSet<&VaultPath> = files.iter().map(|(path, _)| path).collect();
        let gone = self.gone(paths, &there, &blind);
        let mut changes = Changes::default();
        let other = self.other_letters(&gone);
        let mut moved = BTreeSet::new();
        for (path, look) in &files {
            // The same file, under other letters than the log's old name for it: what was agreed on goes with it.
            let Some(old) = other.get(&path.fold_key()).filter(|_| self.row(path).local.is_none()) else { continue };
            let row = self.row(old);
            if row.local.is_some_and(|local| local.look == *look) {
                let new = crate::Row { local: row.local, agreed: row.agreed.clone(), ..self.row(path) };
                let rows = vec![((*old).clone(), crate::Row { local: None, agreed: None, ..row }), (path.clone(), new)];
                self.commit(Changes { rows, ..Changes::default() })?;
                moved.insert((*old).clone());
            }
        }
        for path in gone.into_iter().filter(|path| !moved.contains(path)) {
            let row = crate::Row { local: None, ..self.row(&path) };
            changes.rows.push((path, row));
        }
        for (path, look) in &files {
            self.go_on()?;
            let row = self.row(path);
            if row.local.is_some_and(|l| l.settled && l.look == *look) {
                continue;
            }
            match read(&*self.doors.folder, path, self.doors.clock.now_ms()) {
                Ok(Some(local)) => changes.rows.push((path.clone(), crate::Row { local: Some(local), ..row })),
                // Being written, or gone again: the next pass sees.
                Ok(None) | Err(FolderError::NotFound(_) | FolderError::Changed(_)) => report.again.push(path.clone()),
                Err(FolderError::Gone) => return Err(FolderError::Gone.into()),
                Err(e) => {
                    report.again.push(path.clone());
                    report.problem(path, &e);
                }
            }
            if changes.rows.len() >= BATCH {
                self.commit(std::mem::take(&mut changes))?;
            }
        }
        self.commit(changes)
    }

    /// Files that are gone here and in the log, by what their names are in any letters.
    fn other_letters(&self, gone: &[VaultPath]) -> HashMap<String, VaultPath> {
        let both = gone.iter().filter(|path| self.row(path).there().is_none());
        both.map(|path| (path.fold_key(), path.clone())).collect()
    }

    /// The paths that had a file, were looked for, and were not found.
    fn gone(&self, paths: Option<&[VaultPath]>, there: &BTreeSet<&VaultPath>, blind: &[VaultPath]) -> Vec<VaultPath> {
        let missing = |path: &VaultPath| {
            let unknown = blind.iter().any(|b| b.is_root() || path == b || path.is_in(b));
            !there.contains(path) && !unknown && self.saved.rows[path].local.is_some()
        };
        match paths {
            None => self.saved.rows.keys().filter(|p| missing(p)).cloned().collect(),
            Some(paths) => {
                let mut gone = BTreeSet::new();
                for asked in paths {
                    let under = self.saved.rows.range(asked.clone()..).map(|(path, _)| path);
                    // In the order of the text, `a-b` comes between `a` and `a/b`.
                    let under = under.take_while(|p| p.as_str().starts_with(asked.as_str()));
                    gone.extend(
                        under.filter(|p| *p == asked || asked.is_root() || p.is_in(asked)).filter(|p| missing(p)),
                    );
                }
                gone.into_iter().cloned().collect()
            }
        }
    }
}

/// The content's hash, if the file held still meanwhile.
pub(super) fn read(folder: &dyn Folder, path: &VaultPath, now_ms: i64) -> Result<Option<Local>, FolderError> {
    let Some(before) = folder.look(path)? else { return Ok(None) };
    let mut file = folder.open(path)?;
    let (mut hasher, mut buffer) = (Hasher::new(), vec![0; READ]);
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buffer[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(FolderError::Io(path.clone(), e.to_string())),
        }
    }
    Ok((folder.look(path)? == Some(before)).then(|| Local::new(before, hasher.finish(), now_ms)))
}

impl Report {
    pub(super) fn problem(&mut self, path: &VaultPath, why: &impl std::fmt::Display) {
        self.problems.push(super::Problem { path: path.clone(), why: why.to_string() });
    }
}
