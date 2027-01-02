use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use platform::atomic::{free_path, sync_dir};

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
    New,
    Exchange,
}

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
    #[cfg(target_os = "linux")]
    let done = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, from, libc::AT_FDCWD, to, flag) };
    #[cfg(target_os = "macos")]
    let done = unsafe { libc::renamex_np(from, to, flag) };
    if done == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn rename_with(_: &Path, _: &Path, _: How) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub(crate) fn unsupported(e: &io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error().is_some_and(|e| [libc::ENOSYS, libc::EINVAL, libc::ENOTSUP, libc::EOPNOTSUPP].contains(&e)) {
        return true;
    }
    e.kind() == io::ErrorKind::Unsupported
}

pub(crate) fn refuses_name(e: &io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error().is_some_and(|e| [libc::ENAMETOOLONG, libc::EINVAL, libc::EILSEQ].contains(&e)) {
        return true;
    }
    e.kind() == io::ErrorKind::InvalidFilename
}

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

fn link_once(staged: &Path, to: &Path) -> io::Result<bool> {
    match fs::hard_link(staged, to) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            if !same_file(staged, to) {
                return Ok(false);
            }
        }
        Err(e) if unsupported(&e) || e.kind() == io::ErrorKind::PermissionDenied => {
            return Err(io::ErrorKind::Unsupported.into());
        }
        Err(e) => return Err(e),
    }
    fs::remove_file(staged).ok();
    Ok(true)
}

pub(crate) fn open_plain(path: &Path) -> io::Result<fs::File> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let file = options.open(path)?;
    if file.metadata()?.is_file() { Ok(file) } else { Err(io::ErrorKind::InvalidInput.into()) }
}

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

pub fn respell(from: &Path, to: &Path) -> io::Result<()> {
    if from != to && listed(from) && listed(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)?;
    if !listed(to) {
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

pub fn listed(path: &Path) -> bool {
    let entries = path.parent().and_then(|dir| fs::read_dir(dir).ok());
    entries.into_iter().flatten().flatten().any(|entry| Some(entry.file_name().as_os_str()) == path.file_name())
}

pub fn running(pid: u32) -> bool {
    #[cfg(unix)]
    {
        let Some(pid) = i32::try_from(pid).ok().filter(|pid| *pid > 0) else { return false };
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
