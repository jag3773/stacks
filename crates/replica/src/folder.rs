//! The vault's folder, for the engine. Every file operation is in `store::synced`; here its answers take the engine's
//! words, and a folder that is not the vault any more is told from a file that is gone.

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
    Stamp, StoreError, Vault,
    synced::{Found, StagedFile},
};
use sync::{
    FolderError, Hash,
    doors::{Expect, Folder, Seen, Staged},
    model::Look,
};

mod disks;

use disks::{Disks, away};

/// A git that takes its lock for longer than this was killed, and left it.
const LOCK_LEFT: Duration = Duration::from_secs(600);

/// A vault's folder on this computer.
#[derive(Clone, Debug)]
pub struct VaultFolder {
    vault: Vault,
    /// The folder itself, when it was opened. An unplugged disk leaves an empty one in its place.
    identity: (u64, u64),
    disks: Disks,
}

impl VaultFolder {
    /// `Gone` if there is no such folder. After a `Gone` from anything else, the folder is to be opened again: it may be
    /// back, as another one for the system.
    pub fn open(root: &Path) -> Result<VaultFolder, FolderError> {
        let failed = |e| match e {
            StoreError::NotFound(_) => FolderError::Gone,
            e => told(e),
        };
        // No rule here: each look is given its own.
        let none = Rules::parse([""; 0]).map_err(|e| FolderError::Io(VaultPath::root(), e.to_string()))?;
        let vault = Vault::for_sync(root, none).map_err(failed)?;
        let identity = vault.identity().ok_or(FolderError::Gone)?;
        Ok(VaultFolder { vault, identity, disks: Disks::default() })
    }

    /// The same, with what is remembered in `file` of the disks plugged in there. `Gone` if the vault's own is not.
    pub fn remembering(mut self, file: &Path) -> Result<VaultFolder, FolderError> {
        self.disks = Disks::load(file)?;
        let root = VaultPath::root();
        let found = if self.vault.is_disk(&root) { vec![root.clone()] } else { Vec::new() };
        if self.disks.lost(&self.vault, found)?.contains(&root) { Err(FolderError::Gone) } else { Ok(self) }
    }

    /// After a `Gone`: the folder that is there now under the same name.
    pub fn again(&self) -> Result<VaultFolder, FolderError> {
        let new = VaultFolder::open(self.vault.root())?;
        match self.disks.file() {
            Some(file) => new.remembering(file),
            None => Ok(new),
        }
    }

    /// The vault to give to `store::watch::watch`: it watches what `rules` may let through, hidden folders too. What git
    /// does is not seen there when `.git` is left out: ask `busy` from time to time while it is.
    pub fn watched(&self, rules: &Rules) -> Result<Vault, FolderError> {
        self.held(Vault::for_sync(self.vault.root(), rules.clone()))
    }

    fn here(&self) -> Result<(), FolderError> {
        if self.vault.identity() == Some(self.identity) { Ok(()) } else { Err(FolderError::Gone) }
    }

    /// What was done while the folder was there: if it is not any more, neither a file missing nor an error says
    /// anything of the vault.
    fn held<T>(&self, done: Result<T, StoreError>) -> Result<T, FolderError> {
        self.here()?;
        done.map_err(told)
    }

    fn seen(&self, found: Found) -> Result<Seen, FolderError> {
        self.here()?;
        let Found { files, mut blind, mut skipped, disks } = found;
        for lost in self.disks.lost(&self.vault, disks)? {
            skipped.push(colon(&lost, away()));
            blind.push(lost);
        }
        let files = files.into_iter().map(|(path, stamp)| (path, look(stamp))).collect();
        Ok(Seen { files, blind, skipped })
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

    /// Something that is no file, or the link the path goes through, has a look too: it is not a deletion.
    fn look(&self, p: &VaultPath) -> Result<Option<Look>, FolderError> {
        self.held(self.vault.look(p)).map(|stamp| stamp.map(look))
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

fn look(stamp: Stamp) -> Look {
    Look { size: stamp.size, mtime_ns: stamp.mtime_ns, inode: stamp.inode }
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

/// Where git keeps its state for this folder: `.git`, in it or in the closest folder that holds it, as git looks for it.
/// A file of this name points to the real one, as in a worktree and a submodule.
fn git_folder(root: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(root).ok()?;
    let (root, meta) = real.ancestors().find_map(|dir| Some((dir, fs::metadata(dir.join(".git")).ok()?)))?;
    let git = root.join(".git");
    if meta.is_dir() {
        return Some(git);
    }
    // The file holds one line; anything much longer is something else.
    let text = (meta.is_file() && meta.len() < 1 << 16).then(|| fs::read_to_string(&git).ok())??;
    Some(root.join(text.strip_prefix("gitdir:")?.trim()))
}

/// The lock of a git that was killed. One dated in the future is another computer's, whose clock is ahead: git is there.
fn is_left(lock: &fs::DirEntry) -> bool {
    let date = lock.metadata().and_then(|meta| meta.modified());
    date.is_ok_and(|date| SystemTime::now().duration_since(date).is_ok_and(|age| age > LOCK_LEFT))
}

#[cfg(test)]
mod tests;
