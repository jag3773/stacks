use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use logic::path::VaultPath;
use platform::atomic::{allowed, place, staging, sync_dir};

use super::{
    Before, Result, Sight, Sum,
    change::{Made, Target},
    holding,
};
use crate::{
    error::StoreError,
    files::Vault,
    fs::{alone, rename_new},
    stamp::Stamp,
    swap::replace_if,
};

#[derive(Debug)]
pub struct StagedFile {
    vault: Vault,
    path: VaultPath,
    staged: PathBuf,
    file: fs::File,
    made: Made,
}

impl Vault {
    pub fn stage(&self, p: &VaultPath) -> Result<StagedFile> {
        let failed = |e| StoreError::from_io(p, e);
        let Target { real, home, missing } = self.target(p)?;
        allowed(&real).map_err(failed)?;
        let (staged, file) = match missing.is_empty() && real.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            true => staged_like(&real).map_err(failed)?,
            false => staging(&home.join(p.name())).map_err(failed)?,
        };
        Ok(StagedFile { vault: self.clone(), path: p.clone(), staged, file, made: Made::default() })
    }
}

impl Vault {
    pub fn is_free(&self, p: &VaultPath) -> Result<bool> {
        Ok(self.refuse_taken(p, &self.target(p)?.real).is_ok())
    }
}

impl StagedFile {
    pub fn place(self, expected: Option<&Sum>, mtime_ms: i64) -> Result<Sight> {
        let (vault, path) = (self.vault.clone(), self.path.clone());
        let holds = expected.map(|sum| move |at: &Path| holding(at, sum).is_ok_and(|state| state.is_some()));
        self.place_if(holds, mtime_ms).map(|stamp| vault.sight_of(&path, stamp))
    }

    pub(super) fn place_if(mut self, expected: Option<impl Fn(&Path) -> bool>, mtime_ms: i64) -> Result<Stamp> {
        let path = self.path.clone();
        let failed = |e| StoreError::from_io(&path, e);
        let Target { real, missing, .. } = self.vault.target(&path)?;
        allowed(&real).map_err(failed)?;
        if let Ok(meta) = real.symlink_metadata()
            && meta.is_file()
        {
            self.file.set_permissions(meta.permissions()).map_err(failed)?;
        }
        date(mtime_ms).map(|date| self.file.set_modified(date));
        self.file.sync_all().map_err(failed)?;
        self.made = Made::new(missing).map_err(failed)?;
        self.move_beside(&real).map_err(failed)?;
        let before = Before::of(&real);
        if expected.as_ref().is_some_and(|expected| !expected(&real)) {
            return Err(StoreError::ChangedOnDisk(path));
        }
        let _alone = alone(&real);
        let state = Stamp::of(&self.file.metadata().map_err(failed)?);
        match expected {
            None => {
                self.vault.refuse_taken(&path, &real)?;
                rename_new(&self.staged, &real).map_err(failed)?;
            }
            Some(expected) => {
                if !replace_if(&self.staged, &real, |at| before.is(at) || expected(at)).map_err(failed)? {
                    return Err(StoreError::ChangedOnDisk(path));
                }
                sync_dir(&real);
            }
        }
        self.made.keep();
        Ok(state)
    }

    #[cfg(test)]
    pub(super) fn staged_at(&self) -> PathBuf {
        self.staged.clone()
    }

    fn move_beside(&mut self, real: &Path) -> io::Result<()> {
        if self.staged.parent() == real.parent() {
            return Ok(());
        }
        let beside = real.with_file_name(self.staged.file_name().unwrap_or_default());
        rename_new(&self.staged, &beside)?;
        self.staged = beside;
        Ok(())
    }
}

impl Write for StagedFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        fs::remove_file(&self.staged).ok();
    }
}

fn staged_like(real: &Path) -> io::Result<(PathBuf, fs::File)> {
    let mut file = None;
    let keep = |new: &mut fs::File| new.try_clone().map(|new| file = Some(new));
    let staged = place(real, keep, |staged, _| Ok::<_, io::Error>(staged.to_path_buf()))?;
    Ok((staged, file.ok_or(io::ErrorKind::NotFound)?))
}

fn date(ms: i64) -> Option<SystemTime> {
    let apart = Duration::from_millis(ms.unsigned_abs());
    if ms < 0 { UNIX_EPOCH.checked_sub(apart) } else { UNIX_EPOCH.checked_add(apart) }
}
