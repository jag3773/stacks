//! Every file the rules let through. What is not in the answer is taken for deleted, and then deleted on other devices:
//! so nothing is left out in silence, and a folder the disk does not fully tell of is said to be blind.

use std::{
    collections::{BTreeSet, HashSet},
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use logic::{
    lang::{colon, tr},
    path::VaultPath,
    sync::filter::{Rules, Verdict},
};

use super::{Result, Spot};
use crate::{
    clean,
    files::Vault,
    policy::{may_sync, pruned},
    stamp::Stamp,
    walk::{WalkReport, children, device},
};

/// How many times a folder that changes while it is read is read again.
const TRIES: u32 = 5;

/// What was found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<(VaultPath, Stamp)>,
    /// Folders that could not be read, or not whole: what is missing under them is not known to be gone.
    pub blind: Vec<VaultPath>,
    /// What cannot be synced, and why, for the user.
    pub skipped: Vec<String>,
    /// Folders on another disk than the folder they are in.
    pub disks: Vec<VaultPath>,
}

struct Scan<'a> {
    rules: &'a Rules,
    found: Found,
    /// Folders still to read.
    folders: Vec<(VaultPath, PathBuf)>,
}

impl Vault {
    /// Every file `rules` let through. It reads none, and removes the files that a killed process of ours left.
    pub fn find_files(&self, rules: &Rules) -> Found {
        let mut scan = Scan::new(rules);
        scan.folders.push((VaultPath::root(), self.root.clone()));
        scan.run()
    }

    /// The same for some paths: a file by itself, all there is in a folder, nothing for what is gone.
    pub fn find_files_at(&self, paths: &[VaultPath], rules: &Rules) -> Found {
        let mut scan = Scan::new(rules);
        let mut entered: HashSet<&VaultPath> = HashSet::new();
        // In the order of the paths, a folder comes before all it holds.
        for path in paths.iter().collect::<BTreeSet<_>>() {
            let parent = path.parent();
            if (!path.is_root() && is_under(&parent, &entered)) || pruned(rules, &parent) {
                continue;
            }
            if self.add(&mut scan, path).is_err() {
                scan.found.blind.push(path.clone());
            }
            if scan.folders.last().is_some_and(|(folder, _)| folder == path) {
                entered.insert(path);
            }
        }
        scan.run()
    }

    fn add(&self, scan: &mut Scan, path: &VaultPath) -> Result<()> {
        match self.spot(path)? {
            Spot::Absent => {}
            Spot::Folder => scan.enter(path.clone(), self.absolute(path)),
            Spot::File(_, meta) => scan.file(path.clone(), &meta),
            Spot::Link(_) => scan.skip(path, link()),
            Spot::Other(_) => scan.skip(path, special()),
        }
        Ok(())
    }
}

impl Scan<'_> {
    fn new(rules: &Rules) -> Scan<'_> {
        Scan { rules, found: Found::default(), folders: Vec::new() }
    }

    fn run(mut self) -> Found {
        while let Some((folder, disk)) = self.folders.pop() {
            self.read(&folder, &disk);
        }
        self.found
    }

    /// Reads a folder until it holds still: a disk may leave out of a list a file that is replaced meanwhile, and a file
    /// moved behind the reader's back would be in neither place.
    fn read(&mut self, folder: &VaultPath, disk: &Path) {
        for tried in 1.. {
            let mut once = Scan::new(self.rules);
            let read = state(folder, disk).and_then(|before| {
                let whole = once.read_once(folder, disk, before.1)?;
                Ok((whole, before == state(folder, disk)?))
            });
            match read {
                // The folder itself went away.
                Err(e) if e.kind() == io::ErrorKind::NotFound => return,
                Ok((true, true)) => {}
                Ok(_) if tried < TRIES => {
                    std::thread::sleep(Duration::from_millis(1 << tried));
                    continue;
                }
                _ => once.found.blind.push(folder.clone()),
            }
            self.found.files.append(&mut once.found.files);
            self.found.blind.append(&mut once.found.blind);
            self.found.skipped.append(&mut once.found.skipped);
            self.found.disks.append(&mut once.found.disks);
            self.folders.append(&mut once.folders);
            return;
        }
    }

    /// One reading of what is in the folder itself, on the disk `on`. False if the disk did not tell everything.
    fn read_once(&mut self, folder: &VaultPath, disk: &Path, on: u64) -> io::Result<bool> {
        let mut report = WalkReport::default();
        let mut whole = true;
        for (path, disk, _) in children(folder, disk, &mut report)? {
            if clean::settle(&disk, clean::AGE) {
                continue;
            }
            match disk.symlink_metadata() {
                Ok(meta) if meta.is_dir() => {
                    if device(&meta) != on && !self.rules.prunes(&path) {
                        self.found.disks.push(path.clone());
                    }
                    self.enter(path, disk);
                }
                Ok(meta) if meta.is_file() => self.file(path, &meta),
                Ok(meta) => self.skip(&path, if meta.is_symlink() { link() } else { special() }),
                // Gone since the list was made.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(_) => whole = false,
            }
        }
        self.odd_names(folder, &report);
        Ok(whole && report.partly.is_empty())
    }

    fn odd_names(&mut self, folder: &VaultPath, report: &WalkReport) {
        let name = |disk: &Path| disk.file_name().unwrap_or_default().to_string_lossy().into_owned();
        for disk in &report.twins {
            let Ok(path) = folder.join(&name(disk)) else { continue };
            self.skip(&path, tr("two files have this name", "deux fichiers portent ce nom"));
            // What the other folder of this name holds may be what the vault knew under it.
            if disk.is_dir() && !pruned(self.rules, &path) {
                self.found.blind.push(path);
            }
        }
        for disk in &report.unnamed {
            let why = tr("no file of a vault can have this name", "aucun fichier d'un coffre ne peut porter ce nom");
            let shown = if folder.is_root() { name(disk) } else { format!("{folder}/{}", name(disk)) };
            self.found.skipped.push(colon(shown, why));
        }
    }

    fn enter(&mut self, path: VaultPath, disk: PathBuf) {
        if !self.rules.prunes(&path) {
            self.folders.push((path, disk));
        }
    }

    fn file(&mut self, path: VaultPath, meta: &fs::Metadata) {
        if self.rules.judge(&path, meta.len()) == Verdict::Synced {
            self.found.files.push((path, Stamp::of(meta)));
        }
    }

    /// Said unless the rules leave it out anyway.
    fn skip(&mut self, path: &VaultPath, why: &str) {
        if may_sync(self.rules, path) && !self.rules.prunes(path) {
            self.found.skipped.push(colon(path, why));
        }
    }
}

/// `path` is one of `folders`, or in one.
fn is_under(path: &VaultPath, folders: &HashSet<&VaultPath>) -> bool {
    let mut at = path.clone();
    loop {
        match () {
            () if folders.contains(&at) => return true,
            () if at.is_root() => return false,
            () => at = at.parent(),
        }
    }
}

/// How the folder looks, and the disk it is on. A link that took its place is an error: what it leads to is not read.
/// The vault's own folder may be reached by one.
fn state(folder: &VaultPath, disk: &Path) -> io::Result<(Stamp, u64)> {
    let meta = if folder.is_root() { fs::metadata(disk)? } else { disk.symlink_metadata()? };
    if meta.is_dir() { Ok((Stamp::of(&meta), device(&meta))) } else { Err(io::ErrorKind::NotADirectory.into()) }
}

fn link() -> &'static str {
    tr("a symbolic link, which sync does not follow", "un lien symbolique, que la synchronisation ne suit pas")
}

fn special() -> &'static str {
    tr("not a plain file", "pas un fichier ordinaire")
}
