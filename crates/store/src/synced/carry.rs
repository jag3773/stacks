//! A move from one disk to another: a folder of the vault may be a disk of its own. The system moves nothing between the
//! two, so the file is copied, the copy is checked, and only then the file is removed.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use logic::path::VaultPath;
use platform::atomic::{keep_attributes, staging, sync_dir};

use super::Result;
use crate::{
    error::StoreError,
    fs::{alone, open_plain},
    stamp::Stamp,
};

/// A hidden file of ours, removed unless it got another name.
struct Hidden(PathBuf);

impl Drop for Hidden {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

/// Copies the file at `from` into the folder `to`, has `put` give the copy its name there, and removes the file. `look`
/// refuses one that is not the one to move. `p` is its name in the vault.
// ponytail: what another program saves between the last look and the removal, a few microseconds, is lost; no system has
// a removal that looks first.
pub(super) fn carry(
    p: &VaultPath,
    from: &Path,
    to: &Path,
    look: impl Fn(&Path) -> Result<Stamp>,
    put: impl FnOnce(&Path) -> io::Result<PathBuf>,
) -> Result<Stamp> {
    let failed = |e| StoreError::from_io(p, e);
    let (staged, file) = staging(&to.join("copy")).map_err(failed)?;
    let staged = Hidden(staged);
    copy(from, file).map_err(failed)?;
    let state = look(&staged.0)?;
    let there = put(&staged.0).map_err(failed)?;
    let removed = look(from).and_then(|read| {
        let _alone = alone(from);
        match from.symlink_metadata() {
            Ok(now) if Stamp::of(&now) == read => fs::remove_file(from).map_err(failed),
            _ => Err(StoreError::ChangedOnDisk(p.clone())),
        }
    });
    if let Err(e) = removed {
        // The file stays where it was, and our copy goes, unless another program has written it since.
        if there.symlink_metadata().is_ok_and(|now| Stamp::of(&now) == state) {
            fs::remove_file(&there).ok();
        }
        return Err(e);
    }
    sync_dir(from);
    Ok(state)
}

/// With its date, and all else the other disk can keep.
fn copy(from: &Path, mut to: fs::File) -> io::Result<()> {
    let mut source = open_plain(from)?;
    let meta = source.metadata()?;
    io::copy(&mut source, &mut to)?;
    keep_attributes(from, &meta, &to);
    // Some disks have no permissions, and some no dates.
    to.set_permissions(meta.permissions()).ok();
    meta.modified().and_then(|date| to.set_modified(date)).ok();
    to.sync_all()
}
