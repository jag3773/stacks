//! What sync moves in the vault: a file changes its name, a file goes to the trash, and the folders on the way are made
//! and removed. Each is done only if the file there is the one expected, checked on both sides of the move: what another
//! program saves at the last moment gets its name back.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use logic::{lang::tr, path::VaultPath};
use platform::atomic::{allowed, name_key, sync_dir};

use super::{Before, Result, Spot, Sum, carry::carry, holding, step};
use crate::{
    clean::clean_folder,
    error::StoreError,
    files::Vault,
    fs::{alone, refuses_name, respell, same_file},
    stamp::Stamp,
    trash::{bin, trash_as},
    vault,
};

/// Where a file is to go.
pub(super) struct Target {
    /// Its place.
    pub real: PathBuf,
    /// The deepest folder on the way that exists.
    pub home: PathBuf,
    /// Those to make, in order.
    pub missing: Vec<PathBuf>,
}

impl Vault {
    /// Moves a file that holds `sum`, and says how it looks. The letters of its own name, and of the folders it is in,
    /// may change; any other name that is taken is `NameTaken`. The folders this leaves empty are removed: the user who
    /// moved a folder elsewhere has none left either.
    pub fn rename_holding(&self, from: &VaultPath, to: &VaultPath, sum: &Sum) -> Result<Stamp> {
        self.rename_if(from, to, |at| holding(at, sum))
    }

    /// Moves a file that holds `sum` to the trash, and removes the folders this leaves empty.
    pub fn trash_holding(&self, p: &VaultPath, sum: &Sum) -> Result<()> {
        self.trash_if(p, |at| holding(at, sum))
    }

    /// `expected` gives the state of the file if it is the one to move. It is asked before, and after.
    pub(super) fn rename_if(
        &self,
        from: &VaultPath,
        to: &VaultPath,
        expected: impl Fn(&Path) -> io::Result<Option<Stamp>>,
    ) -> Result<Stamp> {
        self.writable(from)?;
        let old = match self.file(from) {
            // Done already: by a run that was killed before it could say so, or with the folder it is in.
            Err(StoreError::NotFound(_)) => {
                let there = self.file(to).ok().and_then(|at| expected(&at).ok().flatten());
                return there.ok_or_else(|| StoreError::NotFound(from.clone()));
            }
            old => old?,
        };
        let look = |at: &Path| {
            let state = expected(at).map_err(|e| StoreError::from_io(from, e))?;
            state.ok_or_else(|| StoreError::ChangedOnDisk(from.clone()))
        };
        let before = Before::of(&old);
        let state = look(&old)?;
        if from == to {
            return Ok(state);
        }
        let failed = |e| StoreError::from_io(to, e);
        let now = self.respell_folders(from, to)?;
        let old = self.absolute(&now);
        let Target { real, missing, .. } = self.target(to)?;
        allowed(&real).map_err(failed)?;
        let mut made = Made::new(missing).map_err(failed)?;
        let alone = alone(&old);
        let state = match vault::rename(&old, &real) {
            Ok(()) if before.is(&real) => state,
            Ok(()) => look(&real).inspect_err(|_| {
                // If the name is taken again by now, both stay.
                vault::rename(&real, &old).ok();
            })?,
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                drop(alone);
                let put = |copy: &Path| vault::rename(copy, &real).map(|()| real.clone());
                carry(from, &old, real.parent().unwrap_or(&self.root), look, put)?
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StoreError::ChangedOnDisk(from.clone())),
            Err(e) => return Err(failed(e)),
        };
        made.keep();
        self.remove_empty(&now.parent());
        Ok(state)
    }

    pub(super) fn trash_if(&self, p: &VaultPath, expected: impl Fn(&Path) -> io::Result<Option<Stamp>>) -> Result<()> {
        self.writable(p)?;
        // A name there says nothing of what it was, and one more would be sent back as a new file, for ever.
        if p.as_str().split('/').next().is_some_and(|top| name_key(top) == ".trash") {
            let why = tr("it is in the trash already: empty it here", "il est déjà dans la corbeille : videz-la ici");
            return Err(StoreError::Io(p.clone(), io::Error::other(why)));
        }
        let path = self.file(p)?;
        let look = |at: &Path| {
            let state = expected(at).map_err(|e| StoreError::from_io(p, e))?;
            state.ok_or_else(|| StoreError::ChangedOnDisk(p.clone()))
        };
        let before = Before::of(&path);
        look(&path)?;
        let alone = alone(&path);
        let failed = |e| StoreError::from_io(p, e);
        match vault::trash(&self.root, &path) {
            Ok(gone) if before.is(&gone) => {}
            Ok(gone) => drop(look(&gone).inspect_err(|_| {
                // If the name is taken again by now, the newer one stays and this one is in the trash.
                vault::rename(&gone, &path).ok();
            })?),
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                drop(alone);
                let bin = bin(&self.root).map_err(failed)?;
                // A copy cut short by a kill: no scan of sync goes into the trash.
                clean_folder(&bin);
                carry(p, &path, &bin, look, |copy| trash_as(&self.root, copy, &path))?;
            }
            Err(e) => return Err(failed(e)),
        }
        self.remove_empty(&p.parent());
        Ok(())
    }

    /// The way to `p`. `NameTaken` if a link or a file stands where it needs a folder, or a folder in other letters on a
    /// disk that ignores them.
    pub(super) fn target(&self, p: &VaultPath) -> Result<Target> {
        let steps = self.steps(p);
        let failed = |e| StoreError::from_io(p, e);
        let (mut home, mut missing) = (self.root.clone(), Vec::new());
        let last = steps.len().saturating_sub(1);
        for (i, (at, part)) in steps.iter().enumerate() {
            // A name the disk refuses, even in a folder that is not made yet.
            if let Err(e) = home.join(at.file_name().unwrap_or_default()).symlink_metadata()
                && refuses_name(&e)
            {
                return Err(failed(e));
            }
            if i == last || !missing.is_empty() {
                if i < last {
                    missing.push(at.clone());
                }
                continue;
            }
            match step(at, part).map_err(failed)? {
                Spot::Folder => home.clone_from(at),
                Spot::Absent if at.symlink_metadata().is_err() => missing.push(at.clone()),
                _ => return Err(StoreError::NameTaken(p.clone())),
            }
        }
        // After the links, so that one that leaves the vault is told as such.
        let real = self.writable(p)?;
        Ok(Target { real, home, missing })
    }

    /// Another device changed the letters of a folder's name. Where the disk ignores them, both are one folder, and its
    /// name changes with the first of its files to move. Gives the path `from` has then.
    fn respell_folders(&self, from: &VaultPath, to: &VaultPath) -> Result<VaultPath> {
        let parts = |p: &VaultPath| p.as_str().split('/').map(String::from).collect::<Vec<_>>();
        let (mut now, new) = (parts(from), parts(to));
        for i in 0..now.len().min(new.len()) - 1 {
            if now[i] == new[i] {
                continue;
            }
            let Some((at, _)) = self.steps(&VaultPath::new(&now[..=i].join("/"))?).pop() else { break };
            let other = at.with_file_name(&new[i]);
            if name_key(&now[i]) != name_key(&new[i]) || !same_file(&at, &other) {
                break;
            }
            respell(&at, &other).map_err(|e| StoreError::from_io(to, e))?;
            now[i].clone_from(&new[i]);
        }
        Ok(VaultPath::new(&now.join("/"))?)
    }

    /// Removes `folder` and those it is in, up to the first that holds something. Never the vault's own.
    fn remove_empty(&self, folder: &VaultPath) {
        let mut at = folder.clone();
        while !at.is_root() {
            let disk = self.absolute(&at);
            // The system refuses it if anything is there, even since a moment.
            if fs::remove_dir(&disk).is_err() {
                break;
            }
            sync_dir(&disk);
            at = at.parent();
        }
    }
}

/// Folders made on the way to a file, removed if it does not get there.
#[derive(Debug, Default)]
pub(super) struct Made(Vec<PathBuf>);

impl Made {
    pub fn new(missing: Vec<PathBuf>) -> io::Result<Made> {
        let mut made = Made(Vec::new());
        for folder in missing {
            match fs::create_dir(&folder) {
                // Another program made it meanwhile: it is not ours to remove.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() => {}
                done => {
                    done?;
                    // A file said to be there must not vanish with its folder in a power cut.
                    sync_dir(&folder);
                    made.0.push(folder);
                }
            }
        }
        Ok(made)
    }

    pub fn keep(&mut self) {
        self.0.clear();
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        for folder in self.0.iter().rev() {
            fs::remove_dir(folder).ok();
        }
    }
}
