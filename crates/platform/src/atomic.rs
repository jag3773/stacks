//! The one way bytes reach a file: beside it first, then renamed over it. The vault (`store`) and the
//! app's own files (`config`) both write through here, so a kill leaves the old text or the new one.

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// Free path in `dir` for `name.extension` (no dot if `extension` is empty): the name is followed
/// by a number if taken, `name 2.extension`, `name 3.extension`… Nothing is overwritten. Case is
/// ignored (see `name_taken`), and a dangling link counts as taken.
pub fn free_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let taken: HashSet<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_lowercase())
        .collect();
    let dot = if extension.is_empty() { "" } else { "." };
    (1..)
        .map(|n| if n == 1 { format!("{name}{dot}{extension}") } else { format!("{name} {n}{dot}{extension}") })
        .find(|file| !taken.contains(&file.to_lowercase()) && dir.join(file).symlink_metadata().is_err())
        .map(|file| dir.join(file))
        .unwrap()
}

/// `free_path`, created empty in the same step (`create_new`): two writers choosing a name at once
/// never share it, the second one gets the next number.
pub fn create_free(dir: &Path, name: &str, extension: &str) -> io::Result<(PathBuf, fs::File)> {
    loop {
        let path = free_path(dir, name, extension);
        match fs::File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Atomic write: a crash never leaves a truncated note.
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    write_with(path, |file| file.write_all(content.as_ref()))
}

/// `write`, the content produced straight into the file. The file keeps its permissions, and a
/// symbolic link stays one: what it points to is written.
pub fn write_with<E: From<io::Error>>(path: &Path, fill: impl FnOnce(&mut fs::File) -> Result<(), E>) -> Result<(), E> {
    let real = match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let (tmp, mut file) = staging(&real)?;
    let result = (|| {
        if let Ok(meta) = fs::metadata(&real) {
            file.set_permissions(meta.permissions())?;
        }
        fill(&mut file)?;
        // Without `fsync`, a power cut can leave the rename without the data.
        file.sync_all()?;
        fs::rename(&tmp, &real)?;
        sync_dir(&real);
        Ok(())
    })();
    if result.is_err() {
        fs::remove_file(&tmp).ok();
    }
    result
}

/// Makes a rename in the folder of `path` outlive a power cut. A disk that cannot (some network
/// shares) still holds the old text or the new one.
fn sync_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        fs::File::open(dir).and_then(|dir| dir.sync_all()).ok();
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Paths whose next writes fail, so a test can play a failed save on every platform.
#[cfg(any(test, feature = "testing"))]
static REFUSED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Makes every write of `path` fail (`on`), or succeed again.
#[cfg(any(test, feature = "testing"))]
pub fn refuse_writes(path: &Path, on: bool) {
    let mut refused = REFUSED.lock().unwrap();
    refused.retain(|p| p != path);
    if on {
        refused.push(path.to_path_buf());
    }
}

/// A new hidden file beside `path`, for an atomic write. Its name is unique to this process
/// and this write: two files of the same stem (`Note.md`, `Note.csv`), or the app and
/// `stacks mcp` saving the same note at once, never share it.
pub fn staging(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    #[cfg(any(test, feature = "testing"))]
    if REFUSED.lock().unwrap().iter().any(|p| p == path) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused by a test"));
    }
    loop {
        // Not built from the file's name: a name near the length limit would leave no room.
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = path.with_file_name(format!(".stacks-{}-{n}.tmp", std::process::id()));
        match fs::File::create_new(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    #[test]
    fn a_write_keeps_permissions_and_links() {
        let root = crate::scratch::TempDir::new("atomic");
        let (note, link) = (root.join("private.md"), root.join("link.md"));
        fs::write(&note, "old").unwrap();
        fs::set_permissions(&note, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&note, &link).unwrap();
        write(&link, "new").unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "new", "what the link points to is written");
        assert!(link.symlink_metadata().unwrap().is_symlink());
        assert_eq!(fs::metadata(&note).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_file(&note).unwrap();
        assert!(write(&link, "lost").is_err(), "a dangling link is not replaced");
        assert!(link.symlink_metadata().unwrap().is_symlink());
    }
}
