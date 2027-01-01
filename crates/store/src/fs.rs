//! What the standard library cannot ask of the disk: a rename that never destroys a file, whether two
//! paths are one file, whether a process still runs. The one module of this crate with `unsafe` code.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use platform::atomic::{free_path, sync_dir};

/// Moves or renames, and fails with `AlreadyExists` rather than replace what has the new name, even if it
/// appeared a moment ago. On a disk that cannot promise it (some network shares), the name is checked
/// first and a small gap remains.
pub fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    match rename_exclusive(from, to) {
        Err(e) if unsupported(&e) => {
            if to.symlink_metadata().is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)?;
        }
        other => other?,
    }
    sync_dir(to);
    if from.parent() != to.parent() {
        sync_dir(from);
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum How {
    /// Never replaces.
    New,
    /// Each file takes the other's name.
    Exchange,
}

/// The two files change places. An error where the disk cannot do that (`unsupported`).
pub(crate) fn exchange(a: &Path, b: &Path) -> io::Result<()> {
    rename_with(a, b, How::Exchange)
}

fn rename_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    rename_with(from, to, How::New)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn rename_with(from: &Path, to: &Path, how: How) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let (from, to) = (CString::new(from.as_os_str().as_bytes())?, CString::new(to.as_os_str().as_bytes())?);
    let (from, to) = (from.as_ptr(), to.as_ptr());
    #[cfg(target_os = "linux")]
    let flag = match how {
        How::New => libc::RENAME_NOREPLACE,
        How::Exchange => libc::RENAME_EXCHANGE,
    };
    #[cfg(target_os = "macos")]
    let flag = match how {
        How::New => libc::RENAME_EXCL,
        How::Exchange => libc::RENAME_SWAP,
    };
    // SAFETY: both pointers are to C strings that live until the end of this function, and the call only
    // reads them. The kernel checks the paths and the flags, and keeps nothing.
    #[cfg(target_os = "linux")]
    let done = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, from, libc::AT_FDCWD, to, flag) };
    // SAFETY: as above.
    #[cfg(target_os = "macos")]
    let done = unsafe { libc::renamex_np(from, to, flag) };
    if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn rename_with(_: &Path, _: &Path, _: How) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// The kernel or the disk does not know this rename. An invalid argument may mean that or a real mistake
/// (a folder moved into itself), which the plain rename then reports.
pub(crate) fn unsupported(e: &io::Error) -> bool {
    // The last two are one number on Linux, and two on a Mac.
    #[cfg(unix)]
    if e.raw_os_error().is_some_and(|e| [libc::ENOSYS, libc::EINVAL, libc::ENOTSUP, libc::EOPNOTSUPP].contains(&e)) {
        return true;
    }
    e.kind() == io::ErrorKind::Unsupported
}

/// The disk cannot hold a file of this name. An invalid argument means that only where a name was given to the disk.
pub(crate) fn refuses_name(e: &io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error().is_some_and(|e| [libc::ENAMETOOLONG, libc::EINVAL, libc::EILSEQ].contains(&e)) {
        return true;
    }
    e.kind() == io::ErrorKind::InvalidFilename
}

/// Gives `staged` the name `to`, and says whether it did: of two at once, on one computer or on several that share the
/// disk, one wins and the other is told. An error where the disk can promise no such thing: `rename_new` leaves a small
/// gap there.
pub fn rename_once(staged: &Path, to: &Path) -> io::Result<bool> {
    let new = match rename_exclusive(staged, to) {
        Ok(()) => true,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
        Err(e) if unsupported(&e) => link_once(staged, to)?,
        Err(e) => return Err(e),
    };
    sync_dir(to);
    Ok(new)
}

/// The same for a network share, which knows no such rename, and makes a link only if the name is free.
fn link_once(staged: &Path, to: &Path) -> io::Result<bool> {
    match fs::hard_link(staged, to) {
        Ok(()) => {}
        // If it is ours, the answer to a first try was lost, and this is the second.
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if !same_file(staged, to) {
                return Ok(false);
            }
        }
        // What a disk without links answers.
        Err(e) if unsupported(&e) || e.kind() == io::ErrorKind::PermissionDenied => {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Err(e) => return Err(e),
    }
    // Both names are the file: if this one stays, it is cleaned later.
    fs::remove_file(staged).ok();
    Ok(true)
}

/// Opens the plain file at `path` to read it. `InvalidInput` for anything else: a link is not followed, and a pipe does
/// not keep its reader waiting.
pub(crate) fn open_plain(path: &Path) -> io::Result<fs::File> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    // Something else may take the name between the look and the opening.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(path)?;
    if file.metadata()?.is_file() { Ok(file) } else { Err(io::ErrorKind::InvalidInput.into()) }
}

/// Both paths lead to one file: two spellings of its name on a disk that ignores case or accents, or two
/// hard links. A symbolic link is not what it points to.
pub fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let id = |path: &Path| path.symlink_metadata().ok().map(|m| (m.dev(), m.ino()));
        id(a).is_some_and(|a| Some(a) == id(b))
    }
    #[cfg(not(unix))]
    {
        fs::canonicalize(a).is_ok_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b))
    }
}

/// Keeps this app's other processes out of the folder of `path` until it is dropped: two that look at a file at
/// once, then both replace it, would lose the edit of the first. A lock on the folder itself leaves no file, and
/// ends with its process. After a second, or on a disk without locks, it goes on: a save matters more.
/// Other programs know nothing of it: `swap::replace_if` is for them.
pub fn alone(path: &Path) -> Option<fs::File> {
    let dir = fs::File::open(path.parent()?).ok()?;
    for _ in 0..1000 {
        match dir.try_lock() {
            Err(fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(1)),
            Ok(()) => return Some(dir),
            Err(fs::TryLockError::Error(_)) => return None,
        }
    }
    None
}

/// Changes how the name of a file is written, its case or its accents, when `from` and `to` are one file.
/// The file is never without a name: a kill leaves it under the old one, the new one or a numbered one.
pub fn respell(from: &Path, to: &Path) -> io::Result<()> {
    // Two names in the folder: hard links on a disk that tells them apart. The new name is taken.
    if from != to && listed(from) && listed(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)?;
    if !listed(to) {
        // Some systems do nothing when both names are one file: go through a third one.
        let part = |s: Option<&OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
        let dir = to.parent().unwrap_or(Path::new(""));
        let aside: PathBuf = free_path(dir, &part(to.file_stem()), &part(to.extension()));
        rename_new(from, &aside)?;
        if let Err(e) = rename_new(&aside, to) {
            rename_new(&aside, from).ok();
            return Err(e);
        }
    }
    sync_dir(to);
    Ok(())
}

/// The folder holds this very name, byte for byte.
pub fn listed(path: &Path) -> bool {
    let entries = path.parent().and_then(|dir| fs::read_dir(dir).ok());
    entries.into_iter().flatten().flatten().any(|entry| Some(entry.file_name().as_os_str()) == path.file_name())
}

/// The process still runs, or it cannot be told.
pub fn running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Some(pid) = i32::try_from(pid).ok().filter(|pid| *pid > 0) else { return false };
        // SAFETY: signal 0 is never sent: the call only says whether the process exists.
        let exists = unsafe { libc::kill(pid, 0) } == 0;
        exists || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::scratch::TempDir;

    #[test]
    fn a_rename_never_replaces() {
        let root = TempDir::new("rename-new");
        let (a, b, c) = (root.join("a.md"), root.join("b.md"), root.join("c.md"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        assert_eq!(rename_new(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!((fs::read_to_string(&a).unwrap(), fs::read_to_string(&b).unwrap()), ("a".into(), "b".into()));
        rename_new(&a, &c).unwrap();
        assert!(!a.exists() && fs::read_to_string(&c).unwrap() == "a");
        assert_eq!(rename_new(&a, &root.join("d.md")).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn a_name_is_given_once_by_a_rename_or_by_a_link() {
        let root = TempDir::new("rename-once");
        for (n, give) in [rename_once, link_once].into_iter().enumerate() {
            let (a, b, to) = (root.join("a"), root.join("b"), root.join(format!("to{n}")));
            fs::write(&a, "a").unwrap();
            fs::write(&b, "b").unwrap();
            assert!(give(&a, &to).unwrap() && !a.exists());
            assert!(!give(&b, &to).unwrap() && b.exists());
            assert_eq!(fs::read_to_string(&to).unwrap(), "a");
        }
        // The link was made, and the server asked again because its answer was lost.
        let (a, to) = (root.join("a"), root.join("again"));
        fs::write(&a, "a").unwrap();
        fs::hard_link(&a, &to).unwrap();
        assert!(link_once(&a, &to).unwrap() && !a.exists() && to.exists());
    }

    #[cfg(unix)]
    #[test]
    fn two_names_of_one_file_are_told() {
        let root = TempDir::new("same-file");
        let (a, link, soft) = (root.join("a.md"), root.join("A.md"), root.join("soft.md"));
        fs::write(&a, "a").unwrap();
        if !a.exists() || root.join("A.md").exists() {
            return eprintln!("this disk ignores case: skipped");
        }
        fs::hard_link(&a, &link).unwrap();
        std::os::unix::fs::symlink(&a, &soft).unwrap();
        assert!(same_file(&a, &link) && !same_file(&a, &soft) && !same_file(&a, &root.join("none")));
        assert!(!same_file(&root.join("none"), &root.join("none")));
        // Both names are in the folder: neither takes the place of the other.
        assert_eq!(respell(&a, &link).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(a.exists() && link.exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_dead_process_is_told_from_a_live_one() {
        assert!(running(std::process::id()) && running(1));
        let mut child = std::process::Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        assert!(!running(child.id()) && !running(0) && !running(u32::MAX));
    }
}
