//! Keeping the index in step with the files: the first build, the check at launch, and the changes the
//! watcher reports. Each goes through one `Pass`, so they cannot disagree.

use std::{fs, path::Path};

use logic::path::VaultPath;
use rusqlite::Connection;

use super::{Index, pass::Pass, schema};
use crate::{
    error::StoreError,
    files::Vault,
    policy::{EntryInfo, Verdict},
    walk::{Entry, WalkReport, device, entry, walk, walk_from},
};

/// What a refresh did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RefreshStats {
    /// Files seen.
    pub scanned: u64,
    /// Notes whose content was new.
    pub reparsed: u64,
    /// Files that are gone.
    pub removed: u64,
}

/// Where a refresh is. What it reports is saved: a kill loses nothing before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub scanned: u64,
    pub reparsed: u64,
}

impl Index {
    /// Compares every file with the index, by its size and date, and reads again those that differ.
    pub fn refresh(&mut self) -> Result<RefreshStats, StoreError> {
        self.refresh_with(&mut |_| {})
    }

    /// `refresh`, telling where it is after each batch.
    pub fn refresh_with(&mut self, progress: &mut dyn FnMut(Progress)) -> Result<RefreshStats, StoreError> {
        // A vault that cannot be listed (a disk unplugged, a permission withdrawn) is not an empty one.
        let root = VaultPath::root();
        fs::read_dir(self.vault.root()).map_err(|e| StoreError::from_io(&root, e))?;
        if !self.broken.get() {
            match self.pass(&root, progress) {
                Err(e) if schema::is_corrupt(&e) => {}
                other => return Ok(other?),
            }
        }
        // The old connection must let go of the file before it is replaced.
        self.db = Connection::open_in_memory()?;
        self.db = schema::renew(&self.file, &schema::INDEX)?;
        self.renewed += 1;
        self.names.take();
        self.broken.set(false);
        Ok(self.pass(&root, progress)?)
    }

    /// Forgets everything and reads the whole vault again.
    pub fn rebuild(&mut self) -> Result<RefreshStats, StoreError> {
        if schema::clear(&mut self.db).is_err() {
            self.broken.set(true);
        }
        self.names.take();
        self.refresh()
    }

    /// Takes in what changed at these paths: files or folders, created, changed or removed. For the
    /// watcher. A change around a link to a folder makes a whole `refresh`.
    pub fn apply(&mut self, changed: &[VaultPath]) -> Result<(), StoreError> {
        let mut paths = changed.to_vec();
        paths.sort();
        paths.dedup();
        let mut done: Option<VaultPath> = None;
        for path in paths {
            let path = self.outermost(path);
            // Read with the folder that holds it.
            if done.as_ref().is_some_and(|folder| path.is_in(folder)) {
                continue;
            }
            if path.is_root() || self.through_link(&path) {
                return self.refresh().map(drop);
            }
            match self.pass(&path, &mut |_| {}) {
                Ok(_) => {}
                Err(e) if schema::is_corrupt(&e) => {
                    self.broken.set(true);
                    return self.refresh().map(drop);
                }
                Err(e) => return Err(e.into()),
            }
            done = Some(path);
        }
        Ok(())
    }

    /// `path`, or the outermost of its folders that is gone or was a file when the index last saw it: the
    /// watcher may tell of a file before its folder, or never tell of the folder.
    fn outermost(&self, path: VaultPath) -> VaultPath {
        let was_a_file = |p: &VaultPath| {
            let mut found = self.db.prepare_cached("SELECT 1 FROM files WHERE path = ?1")?;
            found.exists([p.as_str()])
        };
        std::iter::successors(Some(path.parent()), |p| Some(p.parent()))
            .take_while(|p| !p.is_root())
            .filter(|p| !self.vault.absolute(p).is_dir() || self.answer(was_a_file(p)))
            .last()
            .unwrap_or(path)
    }

    /// `path`, or a folder it is in, is a link to a folder: only a whole walk knows whether it is followed.
    fn through_link(&self, path: &VaultPath) -> bool {
        self.vault
            .absolute(path)
            .ancestors()
            .take_while(|at| *at != self.vault.root())
            .any(|at| at.symlink_metadata().is_ok_and(|m| m.is_symlink()) && !at.is_file())
    }

    /// Brings `top` and what it holds in step with the disk.
    fn pass(&mut self, top: &VaultPath, progress: &mut dyn FnMut(Progress)) -> rusqlite::Result<RefreshStats> {
        let whole = top.is_root();
        let mut pass = Pass::start(&mut self.db, top)?;
        let mut failed = None;
        let mut sink = |batch: Vec<Entry>| {
            if failed.is_none() {
                match pass.take(batch) {
                    Ok(()) => progress(Progress { scanned: pass.stats.scanned, reparsed: pass.stats.reparsed }),
                    Err(e) => failed = Some(e),
                }
            }
        };
        let vault = &self.vault;
        let report = if whole {
            walk(vault.root(), vault.policy(), &mut sink)
        } else {
            let above = parents(vault, top);
            match look(vault, top) {
                Some(found) => {
                    let (folder, disk) = (found.folder, found.disk.clone());
                    sink(above.into_iter().chain([found]).collect());
                    if folder {
                        walk_from(vault.root(), top, &disk, vault.policy(), &mut sink)
                    } else {
                        WalkReport::default()
                    }
                }
                None => WalkReport::default(),
            }
        };
        if let Some(e) = failed {
            return Err(e);
        }
        let links = !whole && !report.links.is_empty();
        let (stats, renamed) = pass.finish(whole)?;
        if renamed {
            self.names.take();
        }
        if whole {
            self.report = report;
        } else if links {
            return self.pass(&VaultPath::root(), progress);
        }
        Ok(stats)
    }
}

/// The entry at `path` itself, if the scan would send it.
fn look(vault: &Vault, path: &VaultPath) -> Option<Entry> {
    let disk = vault.absolute(path);
    // A disk that ignores case finds a file by any spelling: the one it has is the path.
    if cfg!(any(target_os = "macos", windows)) && !spelled(vault, path, &disk) {
        return None;
    }
    let meta = fs::metadata(&disk).ok().filter(|m| m.is_dir() || m.is_file())?;
    let linked = disk.symlink_metadata().is_ok_and(|m| m.is_symlink());
    let leaves = linked && !fs::canonicalize(&disk).is_ok_and(|real| real.starts_with(vault.real_root()));
    let info = EntryInfo {
        path,
        folder: meta.is_dir(),
        size: meta.len(),
        outside_root: leaves,
        other_device: fs::metadata(vault.root()).is_ok_and(|root| device(&root) != device(&meta)),
    };
    match vault.policy().judge(&info) {
        Verdict::Skip => None,
        verdict => Some(entry(path, &disk, &meta, verdict)),
    }
}

/// Every part of `path` is in its folder under this very name, whatever its accent encoding.
fn spelled(vault: &Vault, path: &VaultPath, disk: &Path) -> bool {
    disk.ancestors().take_while(|at| *at != vault.root()).all(|at| {
        let listed = at.parent().and_then(|dir| fs::read_dir(dir).ok()).into_iter().flatten().flatten();
        let name = at.file_name().unwrap_or_default().to_string_lossy();
        let wanted = VaultPath::new(&name).unwrap_or_else(|_| path.clone());
        listed.map(|e| e.file_name()).any(|n| VaultPath::new(&n.to_string_lossy()).is_ok_and(|n| n == wanted))
    })
}

/// The folders `path` is in, the outermost first.
fn parents(vault: &Vault, path: &VaultPath) -> Vec<Entry> {
    let mut above: Vec<Entry> = std::iter::successors(Some(path.parent()), |p| Some(p.parent()))
        .take_while(|p| !p.is_root())
        .filter_map(|p| look(vault, &p))
        .collect();
    above.reverse();
    above
}
