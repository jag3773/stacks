//! Private folders for files that serve one step, outside the vault.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const PREFIX: &str = "stacks-private-";

/// A new empty folder that only this user can open.
pub fn folder() -> io::Result<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let mut dir = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut dir, 0o700);
    loop {
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().subsec_nanos();
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{PREFIX}{}-{n}-{time:x}", std::process::id()));
        // Never one that is there: somebody else could have made it, open to all.
        match dir.create(&path) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| path),
        }
    }
}

/// Removes a folder that `folder` gave, and what is in it. Any other path is left alone.
pub fn remove(path: &Path) {
    let ours = path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(PREFIX));
    if ours && path.parent() == Some(&std::env::temp_dir()) {
        fs::remove_dir_all(path).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_new_and_private_and_only_ours_are_removed() {
        let (a, b) = (folder().unwrap(), folder().unwrap());
        assert_ne!(a, b);
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&a).unwrap().permissions()) & 0o777, 0o700);
        fs::write(a.join("copy.pdf"), "x").unwrap();
        [&a, &b].into_iter().for_each(|dir| remove(dir));
        assert!(!a.exists() && !b.exists());
        let other = crate::scratch::TempDir::new("not-ours");
        remove(&other);
        remove(&other.join(format!("{PREFIX}1")));
        assert!(other.exists());
    }
}
