use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use logic::{
    lang::colon,
    path::VaultPath,
    sync::{
        filter::Rules,
        git_state::{self, Busy},
    },
};
use store::{
    StoreError, Vault,
    synced::{Found, Sight, StagedFile},
};
use sync::{
    FolderError, Hash,
    doors::{Expect, Folder, Seen, Staged},
    model::Look,
};

mod disks;

use disks::{Disks, away};

const LOCK_LEFT: Duration = Duration::from_secs(600);

#[derive(Clone, Debug)]
pub struct VaultFolder {
    vault: Vault,
    identity: (u64, u64),
    disks: Disks,
}

impl VaultFolder {
    pub fn open(root: &Path) -> Result<VaultFolder, FolderError> {
        let failed = |e| match e {
            StoreError::NotFound(_) => FolderError::Gone,
            e => told(e),
        };
        let none = Rules::parse([""; 0]).map_err(|e| FolderError::Io(VaultPath::root(), e.to_string()))?;
        let vault = Vault::for_sync(root, none).map_err(failed)?;
        let identity = vault.identity().ok_or(FolderError::Gone)?;
        Ok(VaultFolder { vault, identity, disks: Disks::default() })
    }

    pub fn remembering(mut self, file: &Path) -> Result<VaultFolder, FolderError> {
        self.disks = Disks::load(file)?;
        let root = VaultPath::root();
        let found = if self.vault.is_disk(&root) { vec![root.clone()] } else { Vec::new() };
        if self.disks.lost(&self.vault, found)?.contains(&root) { Err(FolderError::Gone) } else { Ok(self) }
    }

    pub fn again(&self) -> Result<VaultFolder, FolderError> {
        let new = VaultFolder::open(self.vault.root())?;
        match self.disks.file() {
            Some(file) => new.remembering(file),
            None => Ok(new),
        }
    }

    pub fn watched(&self, rules: &Rules) -> Result<Vault, FolderError> {
        self.held(Vault::for_sync(self.vault.root(), rules.clone()))
    }

    fn here(&self) -> Result<(), FolderError> {
        if self.vault.identity() == Some(self.identity) { Ok(()) } else { Err(FolderError::Gone) }
    }

    fn held<T>(&self, done: Result<T, StoreError>) -> Result<T, FolderError> {
        self.here()?;
        done.map_err(told)
    }

    fn seen(&self, found: Found) -> Result<Seen, FolderError> {
        self.here()?;
        let Found { files, mut blind, unread, mut skipped, disks } = found;
        for lost in self.disks.lost(&self.vault, disks)? {
            skipped.push(colon(&lost, away()));
            blind.push(lost);
        }
        let files = files.into_iter().map(|(path, sight)| (path, look(sight))).collect();
        Ok(Seen { files, blind, unread, skipped })
    }
}

impl Folder for VaultFolder {
    fn scan(&self, rules: &Rules) -> Result<Seen, FolderError> {
        self.here()?;
        self.seen(self.vault.find_files(rules))
    }

    fn look_at(&self, paths: &[VaultPath], rules: &Rules) -> Result<Seen, FolderError> {
        self.here()?;
        self.seen(self.vault.find_files_at(paths, rules))
    }

    fn look(&self, p: &VaultPath) -> Result<Option<Look>, FolderError> {
        self.held(self.vault.look(p)).map(|sight| sight.map(look))
    }

    fn is_free(&self, p: &VaultPath) -> Result<bool, FolderError> {
        self.held(self.vault.is_free(p))
    }

    fn open(&self, p: &VaultPath) -> Result<Box<dyn Read + Send>, FolderError> {
        Ok(Box::new(self.held(self.vault.open_file(p))?))
    }

    fn stage(&self, p: &VaultPath) -> Result<Box<dyn Staged>, FolderError> {
        self.here()?;
        self.disks.refuse(&self.vault, p)?;
        let file = self.held(self.vault.stage(p))?;
        Ok(Box::new(Receiving { folder: self.clone(), file }))
    }

    fn rename(&self, from: &VaultPath, to: &VaultPath, expect: Hash) -> Result<Look, FolderError> {
        self.here()?;
        self.disks.refuse(&self.vault, to)?;
        self.held(self.vault.rename_holding(from, to, &expect.0)).map(look)
    }

    fn trash(&self, p: &VaultPath, expect: Hash) -> Result<(), FolderError> {
        self.here()?;
        self.held(self.vault.trash_holding(p, &expect.0))
    }

    fn busy(&self) -> Option<Busy> {
        let names = git_folder(self.vault.root()).and_then(|dir| fs::read_dir(dir).ok())?;
        let names = names.flatten().filter(|entry| entry.file_name() != "index.lock" || !is_left(entry));
        let names: Vec<String> = names.filter_map(|entry| entry.file_name().into_string().ok()).collect();
        git_state::busy(names.iter().map(String::as_str))
    }
}

struct Receiving {
    folder: VaultFolder,
    file: StagedFile,
}

impl Write for Receiving {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Staged for Receiving {
    fn place(self: Box<Self>, expect: Expect, mtime: i64) -> Result<Look, FolderError> {
        let Receiving { folder, file } = *self;
        folder.here()?;
        let expected = match &expect {
            Expect::Absent => None,
            Expect::Holds(hash) => Some(&hash.0),
        };
        folder.held(file.place(expected, mtime)).map(look)
    }
}

fn look(sight: Sight) -> Look {
    let Sight { size, mtime_ns, inode, changed_ns } = sight;
    Look { size, mtime_ns, inode, changed_ns }
}

fn told(e: StoreError) -> FolderError {
    let why = e.why();
    match e {
        e if e.is_unholdable() => FolderError::CannotHold(e.path().cloned().unwrap_or_default()),
        StoreError::NameTaken(p) | StoreError::NotAFile(p) => FolderError::Taken(p),
        StoreError::NotFound(p) => FolderError::NotFound(p),
        StoreError::ChangedOnDisk(p) => FolderError::Changed(p),
        e => FolderError::Io(e.path().cloned().unwrap_or_default(), why),
    }
}

fn git_folder(root: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(root).ok()?;
    let (root, meta) = real.ancestors().find_map(|dir| Some((dir, fs::metadata(dir.join(".git")).ok()?)))?;
    let git = root.join(".git");
    if meta.is_dir() {
        return Some(git);
    }
    let text = (meta.is_file() && meta.len() < 1 << 16).then(|| fs::read_to_string(&git).ok())??;
    Some(root.join(text.strip_prefix("gitdir:")?.trim()))
}

fn is_left(lock: &fs::DirEntry) -> bool {
    let date = lock.metadata().and_then(|meta| meta.modified());
    date.is_ok_and(|date| SystemTime::now().duration_since(date).is_ok_and(|age| age > LOCK_LEFT))
}

#[cfg(test)]
mod tests;
