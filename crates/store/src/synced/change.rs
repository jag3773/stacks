use std::{
    fs, io,
    path::{Path, PathBuf},
};

use logic::{lang::tr, path::VaultPath};
use platform::atomic::{allowed, name_key, sync_dir};

use super::{Before, Result, Sight, Spot, Sum, carry::carry, holding, step};
use crate::{
    clean::clean_folder,
    error::StoreError,
    files::Vault,
    fs::{alone, refuses_name, respell, same_file},
    stamp::Stamp,
    trash::{bin, trash_as},
    vault,
};

pub(super) struct Target {
    pub real: PathBuf,
    pub home: PathBuf,
    pub missing: Vec<PathBuf>,
}

impl Vault {
    pub fn rename_holding(&self, from: &VaultPath, to: &VaultPath, sum: &Sum) -> Result<Sight> {
        self.rename_if(from, to, |at| holding(at, sum)).map(|stamp| self.sight_of(to, stamp))
    }

    pub fn trash_holding(&self, p: &VaultPath, sum: &Sum) -> Result<()> {
        self.trash_if(p, |at| holding(at, sum))
    }

    pub(super) fn rename_if(
        &self,
        from: &VaultPath,
        to: &VaultPath,
        expected: impl Fn(&Path) -> io::Result<Option<Stamp>>,
    ) -> Result<Stamp> {
        self.writable(from)?;
        let old = match self.file(from) {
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
                vault::rename(&gone, &path).ok();
            })?),
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                drop(alone);
                let bin = bin(&self.root).map_err(failed)?;
                clean_folder(&bin);
                carry(p, &path, &bin, look, |copy| trash_as(&self.root, copy, &path))?;
            }
            Err(e) => return Err(failed(e)),
        }
        self.remove_empty(&p.parent());
        Ok(())
    }

    pub(super) fn target(&self, p: &VaultPath) -> Result<Target> {
        let steps = self.steps(p);
        let failed = |e| StoreError::from_io(p, e);
        let (mut home, mut missing) = (self.root.clone(), Vec::new());
        let last = steps.len().saturating_sub(1);
        for (i, (at, part)) in steps.iter().enumerate() {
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
        let real = self.writable(p)?;
        Ok(Target { real, home, missing })
    }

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

    fn remove_empty(&self, folder: &VaultPath) {
        let mut at = folder.clone();
        while !at.is_root() {
            let disk = self.absolute(&at);
            if fs::remove_dir(&disk).is_err() {
                break;
            }
            sync_dir(&disk);
            at = at.parent();
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Made(Vec<PathBuf>);

impl Made {
    pub fn new(missing: Vec<PathBuf>) -> io::Result<Made> {
        let mut made = Made(Vec::new());
        for folder in missing {
            match fs::create_dir(&folder) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() => {}
                done => {
                    done?;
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
