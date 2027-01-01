//! A file received by sync: filled out of sight, on the disk it will stay on, then put in place in one step, if what is
//! there is still what was expected.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use logic::path::VaultPath;
use platform::atomic::{allowed, place, staging, sync_dir};

use super::{
    Before, Result, Sum,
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

/// A file being received, hidden on the disk it will stay on. Dropped before it is placed, it leaves nothing.
#[derive(Debug)]
pub struct StagedFile {
    vault: Vault,
    path: VaultPath,
    staged: PathBuf,
    file: fs::File,
    /// Removed after the file, which may be in them.
    made: Made,
}

impl Vault {
    /// A new file to fill, that `StagedFile::place` puts at `p`. A name that the disk or another file refuses is told
    /// now, where it can be, and not once everything is received.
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
    /// Whether `StagedFile::place` would find the name free: no other has it, in any letters.
    pub fn is_free(&self, p: &VaultPath) -> Result<bool> {
        Ok(self.refuse_taken(p, &self.target(p)?.real).is_ok())
    }
}

impl StagedFile {
    /// Puts the file in place, dated `mtime_ms` (milliseconds since 1970), if what is there holds `expected`, or if
    /// nothing is there when that is `None`. Otherwise `ChangedOnDisk`, or `NameTaken`. Gives its look.
    pub fn place(self, expected: Option<&Sum>, mtime_ms: i64) -> Result<Stamp> {
        self.place_if(
            expected.map(|sum| move |at: &Path| holding(at, sum).is_ok_and(|state| state.is_some())),
            mtime_ms,
        )
    }

    pub(super) fn place_if(mut self, expected: Option<impl Fn(&Path) -> bool>, mtime_ms: i64) -> Result<Stamp> {
        let path = self.path.clone();
        let failed = |e| StoreError::from_io(&path, e);
        let Target { real, missing, .. } = self.vault.target(&path)?;
        allowed(&real).map_err(failed)?;
        // They may have changed since the file was staged.
        if let Ok(meta) = real.symlink_metadata()
            && meta.is_file()
        {
            self.file.set_permissions(meta.permissions()).map_err(failed)?;
        }
        // A disk that keeps no such date takes the file all the same.
        date(mtime_ms).map(|date| self.file.set_modified(date));
        self.file.sync_all().map_err(failed)?;
        self.made = Made::new(missing).map_err(failed)?;
        self.move_beside(&real).map_err(failed)?;
        let before = Before::of(&real);
        if expected.as_ref().is_some_and(|expected| !expected(&real)) {
            return Err(StoreError::ChangedOnDisk(path));
        }
        let _alone = alone(&real);
        // The state of our own file, not of what another program may write a moment later.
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

    /// The file waits in the folder that existed when it was staged. Killed on its way to its place, it is then looked
    /// for beside it.
    fn move_beside(&mut self, real: &Path) -> io::Result<()> {
        if self.staged.parent() == real.parent() {
            return Ok(());
        }
        // No other file has this name: it is unique to this process.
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
        // Gone if it was placed.
        fs::remove_file(&self.staged).ok();
    }
}

/// An empty staged file with the owner, permissions and attributes of the one at `real`. `atomic::place` gives them, and
/// this is its first half: nothing takes the place of anything yet.
fn staged_like(real: &Path) -> io::Result<(PathBuf, fs::File)> {
    let mut file = None;
    // The handle is taken before the permissions, which may forbid to write.
    let keep = |new: &mut fs::File| new.try_clone().map(|new| file = Some(new));
    let staged = place(real, keep, |staged, _| Ok::<_, io::Error>(staged.to_path_buf()))?;
    Ok((staged, file.ok_or(io::ErrorKind::NotFound)?))
}

fn date(ms: i64) -> Option<SystemTime> {
    let apart = Duration::from_millis(ms.unsigned_abs());
    if ms < 0 { UNIX_EPOCH.checked_sub(apart) } else { UNIX_EPOCH.checked_add(apart) }
}
