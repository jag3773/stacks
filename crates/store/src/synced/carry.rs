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

struct Hidden(PathBuf);

impl Drop for Hidden {
    fn drop(&mut self) {
        fs::remove_file(&self.0).ok();
    }
}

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
        if there.symlink_metadata().is_ok_and(|now| Stamp::of(&now) == state) {
            fs::remove_file(&there).ok();
        }
        return Err(e);
    }
    sync_dir(from);
    Ok(state)
}

fn copy(from: &Path, mut to: fs::File) -> io::Result<()> {
    let mut source = open_plain(from)?;
    let meta = source.metadata()?;
    io::copy(&mut source, &mut to)?;
    keep_attributes(from, &meta, &to);
    to.set_permissions(meta.permissions()).ok();
    meta.modified().and_then(|date| to.set_modified(date)).ok();
    to.sync_all()
}
