//! One program at a time: a lock on a file, which ends with the process that holds it, however it ends.

use std::{
    fs::{File, TryLockError},
    io,
    path::Path,
};

/// Holds the lock as long as what it returns is kept. `None`: another program has it, or this one already.
pub fn take(path: &Path) -> io::Result<Option<File>> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = File::options().create(true).truncate(false).write(true).open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_is_held_by_one_and_free_once_dropped() {
        let dir = crate::scratch::TempDir::new("lock");
        let path = dir.join("sub/lock");
        let held = take(&path).unwrap();
        assert!(held.is_some());
        assert!(take(&path).unwrap().is_none());
        drop(held);
        assert!(take(&path).unwrap().is_some());
    }
}
