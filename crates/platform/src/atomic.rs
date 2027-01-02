use std::{
    collections::HashSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub fn name_key(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.to_lowercase().nfc().collect() }
}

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

pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    write_with(path, |file| file.write_all(content.as_ref()))
}

pub fn write_with<E: From<io::Error>>(path: &Path, fill: impl FnOnce(&mut fs::File) -> Result<(), E>) -> Result<(), E> {
    place(path, fill, |staged, real| Ok(fs::rename(staged, real)?))
}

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

pub fn keep_attributes(real: &Path, meta: &fs::Metadata, file: &fs::File) {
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

pub fn sync_dir(path: &Path) {
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        fs::File::open(dir).and_then(|dir| dir.sync_all()).ok();
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(any(test, feature = "testing"))]
static REFUSED: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

#[cfg(any(test, feature = "testing"))]
pub fn refuse_writes(path: &Path, on: bool) {
    let mut refused = REFUSED.lock().unwrap();
    refused.retain(|p| p != path);
    if on {
        refused.push(path.to_path_buf());
    }
}

pub fn allowed(path: &Path) -> io::Result<()> {
    #[cfg(any(test, feature = "testing"))]
    if REFUSED.lock().unwrap().iter().any(|p| p == path) {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "refused by a test"));
    }
    let _ = path;
    Ok(())
}

pub fn staged_by(name: &str) -> Option<u32> {
    let (pid, n) = name.strip_prefix(".stacks-")?.strip_suffix(".tmp")?.split_once('-')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if digits(pid) && digits(n) { pid.parse().ok() } else { None }
}

pub fn staging(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    allowed(path)?;
    loop {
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
