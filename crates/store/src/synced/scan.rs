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

use super::{Result, Sight, Spot};
use crate::{
    clean,
    files::Vault,
    policy::pruned,
    stamp::Stamp,
    walk::{WalkReport, children, device},
};

const TRIES: u32 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub files: Vec<(VaultPath, Sight)>,
    pub blind: Vec<VaultPath>,
    pub unread: Vec<VaultPath>,
    pub skipped: Vec<String>,
    pub disks: Vec<VaultPath>,
}

struct Scan<'a> {
    rules: &'a Rules,
    found: Found,
    folders: Vec<(VaultPath, PathBuf)>,
}

impl Vault {
    pub fn find_files(&self, rules: &Rules) -> Found {
        let mut scan = Scan::new(rules);
        scan.folders.push((VaultPath::root(), self.root.clone()));
        scan.run()
    }

    pub fn find_files_at(&self, paths: &[VaultPath], rules: &Rules) -> Found {
        let mut scan = Scan::new(rules);
        let mut entered: HashSet<&VaultPath> = HashSet::new();
        for path in paths.iter().collect::<BTreeSet<_>>() {
            let parent = path.parent();
            if (!path.is_root() && is_under(&parent, &entered)) || pruned(rules, &parent) {
                continue;
            }
            if self.add(&mut scan, path).is_err() {
                scan.found.miss(path);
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

impl Found {
    fn miss(&mut self, folder: &VaultPath) {
        self.blind.push(folder.clone());
        self.unread.push(folder.clone());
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

    fn read(&mut self, folder: &VaultPath, disk: &Path) {
        for tried in 1.. {
            let mut once = Scan::new(self.rules);
            let read = state(folder, disk).and_then(|before| {
                let whole = once.read_once(folder, disk, before.1)?;
                Ok((whole, before == state(folder, disk)?))
            });
            match read {
                Err(e) if e.kind() == io::ErrorKind::NotFound => return,
                Ok((true, true)) => {}
                Ok(_) if tried < TRIES => {
                    std::thread::sleep(Duration::from_millis(1 << tried));
                    continue;
                }
                _ => once.found.miss(folder),
            }
            self.found.files.append(&mut once.found.files);
            self.found.blind.append(&mut once.found.blind);
            self.found.unread.append(&mut once.found.unread);
            self.found.skipped.append(&mut once.found.skipped);
            self.found.disks.append(&mut once.found.disks);
            self.folders.append(&mut once.folders);
            return;
        }
    }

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
        if !clean::is_staging(path.name()) && self.rules.judge(&path, meta.len()) == Verdict::Synced {
            self.found.files.push((path, Sight::of(meta)));
        }
    }

    fn skip(&mut self, path: &VaultPath, why: &str) {
        if self.rules.may_sync(path) && !self.rules.prunes(path) {
            self.found.skipped.push(colon(path, why));
        }
    }
}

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
