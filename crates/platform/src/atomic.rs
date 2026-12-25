//! The one way bytes reach a file: beside it first, then renamed over it. The vault (`store`) and the
//! app's own files (`config`) both write through here, so a kill leaves the old text or the new one.

use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

/// The key under which two file names are the same name: whatever their case and their accent encoding.
/// The disks of macOS and Windows ignore both, so such names are one there, and a trap elsewhere.
/// Same rule as `logic::path::VaultPath::fold_key`.
pub fn name_key(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.to_lowercase().nfc().collect() }
}

/// Free path in `dir` for `name.extension` (no dot if `extension` is empty): the name is followed
/// by a number if taken, `name 2.extension`, `name 3.extension`… Nothing is overwritten. Case and
/// accent encoding are ignored (see `name_key`), and a dangling link counts as taken.
pub fn free_path(dir: &Path, name: &str, extension: &str) -> PathBuf {
    let taken: HashSet<String> =
        fs::read_dir(dir).into_iter().flatten().flatten().map(|e| name_key(&e.file_name().to_string_lossy())).collect();
    let dot = if extension.is_empty() { "" } else { "." };
    (1..)
        .map(|n| if n == 1 { format!("{name}{dot}{extension}") } else { format!("{name} {n}{dot}{extension}") })
        .find(|file| !taken.contains(&name_key(file)) && dir.join(file).symlink_metadata().is_err())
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
    place(path, fill, |staged, real| Ok(fs::rename(staged, real)?))
}

/// `write` over a file that is still the one the caller knows: `still` looks at it last, just before it is
/// replaced. False when it says no, and nothing is written.
pub fn write_if(path: &Path, content: &[u8], still: impl FnOnce(&Path) -> bool) -> io::Result<bool> {
    let refused = |real: &Path| io::Error::new(io::ErrorKind::ResourceBusy, real.display().to_string());
    let mut same = true;
    let done = place(
        path,
        |file| file.write_all(content),
        |staged, real| {
            same = still(real);
            if same { fs::rename(staged, real) } else { Err(refused(real)) }
        },
    );
    if same { done.map(|()| true) } else { Ok(false) }
}

/// The steps of every write. `fill` writes the content into a file staged beside the real one; once it is
/// safe on disk, `swap` moves it from there (first path) to its place (second path), or refuses. After an
/// error the real file is as it was, and nothing staged is left.
///
/// The new file takes the owner, permissions and attributes of the old one. A hard link does not survive:
/// the other names of the file keep the old content.
pub fn place<T, E: From<io::Error>>(
    path: &Path,
    fill: impl FnOnce(&mut fs::File) -> Result<(), E>,
    swap: impl FnOnce(&Path, &Path) -> Result<T, E>,
) -> Result<T, E> {
    let real = match path.symlink_metadata() {
        Ok(meta) if meta.is_symlink() => fs::canonicalize(path)?,
        _ => path.to_path_buf(),
    };
    let (tmp, mut file) = staging(&real)?;
    let result = (|| {
        if let Ok(meta) = fs::metadata(&real) {
            keep_attributes(&real, &meta, &file);
            file.set_permissions(meta.permissions())?;
        }
        fill(&mut file)?;
        // Without `fsync`, a power cut can leave the rename without the data.
        file.sync_all()?;
        let done = swap(&tmp, &real)?;
        sync_dir(&real);
        Ok(done)
    })();
    if result.is_err() {
        fs::remove_file(&tmp).ok();
    }
    result
}

/// Gives `file` what the file at `real` carries besides its content: owner, extended attributes (the tags
/// of the Finder), creation date. As far as the disk and the user's rights allow: a save matters more.
fn keep_attributes(real: &Path, meta: &fs::Metadata, file: &fs::File) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, fchown};
        use xattr::FileExt;
        if file.metadata().is_ok_and(|new| (new.uid(), new.gid()) != (meta.uid(), meta.gid())) {
            fchown(file, Some(meta.uid()), Some(meta.gid())).ok();
        }
        for name in xattr::list(real).into_iter().flatten() {
            if let Ok(Some(value)) = xattr::get(real, &name) {
                file.set_xattr(&name, &value).ok();
            }
        }
    }
    #[cfg(target_os = "macos")]
    if let Ok(created) = meta.created() {
        use std::os::macos::fs::FileTimesExt;
        file.set_times(fs::FileTimes::new().set_created(created)).ok();
    }
    #[cfg(not(unix))]
    let _ = (real, meta, file);
}

/// Makes a rename in the folder of `path` outlive a power cut. A disk that cannot (some network
/// shares) still holds the old text or the new one.
pub fn sync_dir(path: &Path) {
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

/// Whether a test refuses the writes of `path`; always fine in the app. Asked before the first step of an
/// operation in several steps, so it is refused whole.
pub fn allowed(path: &Path) -> io::Result<()> {
    #[cfg(any(test, feature = "testing"))]
    if REFUSED.lock().unwrap().iter().any(|p| p == path) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused by a test"));
    }
    let _ = path;
    Ok(())
}

/// Whether `name` is one `staging` gives: the process that made it, if so.
pub fn staged_by(name: &str) -> Option<u32> {
    let (pid, n) = name.strip_prefix(".stacks-")?.strip_suffix(".tmp")?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(pid) && digits(n) { pid.parse().ok() } else { None }
}

/// A new hidden file beside `path`, for an atomic write. Its name is unique to this process
/// and this write: two files of the same stem (`Note.md`, `Note.csv`), or the app and
/// `stacks mcp` saving the same note at once, never share it.
pub fn staging(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    allowed(path)?;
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

    #[test]
    fn a_write_that_expects_another_file_leaves_no_trace() {
        let root = crate::scratch::TempDir::new("write-if");
        let file = root.join("a.pdf");
        fs::write(&file, "theirs").unwrap();
        assert!(!write_if(&file, b"ours", |_| false).unwrap());
        assert_eq!((fs::read(&file).unwrap(), fs::read_dir(&root).unwrap().count()), (b"theirs".to_vec(), 1));
        assert!(write_if(&file, b"ours", |real| fs::read(real).unwrap() == b"theirs").unwrap());
        assert_eq!(fs::read(&file).unwrap(), b"ours");
        assert!(write_if(&root.join("no/a.pdf"), b"ours", |_| true).is_err());
    }

    #[test]
    fn a_write_keeps_the_attributes_of_the_file() {
        let root = crate::scratch::TempDir::new("attributes");
        let note = root.join("tagged.md");
        fs::write(&note, "old").unwrap();
        if xattr::set(&note, "user.stacks.test", b"red").is_err() {
            return eprintln!("this disk keeps no attributes: skipped");
        }
        write(&note, "new").unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), "new");
        assert_eq!(xattr::get(&note, "user.stacks.test").unwrap().as_deref(), Some(&b"red"[..]));
    }

    #[test]
    fn a_free_name_ignores_the_encoding_of_accents() {
        let root = crate::scratch::TempDir::new("free-accents");
        fs::write(root.join("Cafe\u{301}.md"), "").unwrap();
        assert_eq!(free_path(&root, "caf\u{e9}", "md"), root.join("caf\u{e9} 2.md"));
    }

    #[test]
    fn only_our_own_staging_names_are_recognised() {
        assert_eq!(staged_by(".stacks-12-3.tmp"), Some(12));
        for other in [".stacks-12-3.tmp2", ".stacks-12.tmp", ".stacks--3.tmp", ".stacks-+1-3.tmp", ".stacks-1-2-3.tmp"]
        {
            assert_eq!(staged_by(other), None, "{other}");
        }
    }
}
