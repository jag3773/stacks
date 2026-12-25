//! What the standard library cannot ask of the disk: a rename that never destroys a file, whether two
//! paths are one file, whether a process still runs. The one module of this crate with `unsafe` code.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use platform::atomic::{free_path, sync_dir};

use crate::stamp::Stamp;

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

/// Puts `staged` at `real`, unless what is there is not `expected`: it says whether it did, and `staged` is gone
/// if so. Another program may save between a look and a rename, and a plain rename would destroy what it saved.
/// So the two files change places, and the one that comes out is looked at. Where the disk cannot do that, the
/// gap remains.
pub fn replace_if(staged: &Path, real: &Path, expected: impl Fn(&Path) -> bool) -> io::Result<bool> {
    if !expected(real) {
        return Ok(false);
    }
    let state = |path: &Path| path.symlink_metadata().map(|meta| Stamp::of(&meta));
    let own = state(staged)?;
    match rename_with(staged, real, How::Exchange) {
        Err(e) if unsupported(&e) => return fs::rename(staged, real).map(|()| true),
        done => done?,
    }
    if expected(staged) {
        fs::remove_file(staged)?;
        return Ok(true);
    }
    // Its file goes back. If it saved once more meanwhile, over ours, that newer one came out: it goes back too.
    if rename_with(staged, real, How::Exchange).is_err() {
        // Ours was deleted meanwhile. The caller deletes `staged`, and this one is not ours: it takes its name back.
        return rename_new(staged, real).map(|()| false);
    }
    if state(staged)? != own {
        rename_with(staged, real, How::Exchange)?;
    }
    Ok(false)
}

#[derive(Clone, Copy)]
enum How {
    /// Never replaces.
    New,
    /// Each file takes the other's name.
    Exchange,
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
fn unsupported(e: &io::Error) -> bool {
    #[cfg(unix)]
    if matches!(e.raw_os_error(), Some(libc::ENOSYS | libc::EINVAL | libc::ENOTSUP)) {
        return true;
    }
    e.kind() == io::ErrorKind::Unsupported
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
/// Other programs know nothing of it: `replace_if` is for them.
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

    /// `expected` is asked twice: the second look is at what the exchange took out.
    #[test]
    fn a_file_saved_at_the_last_moment_comes_back() {
        let root = TempDir::new("replace-if");
        let (staged, real) = (root.join("staged"), root.join("a.md"));
        let text = |path: &Path| fs::read_to_string(path).unwrap();
        let put = |path: &Path, text: &str| fs::write(path, text).unwrap();
        put(&staged, "ours");
        put(&real, "old");
        assert!(!replace_if(&staged, &real, |_| false).unwrap());
        assert!(replace_if(&staged, &real, |path| text(path) == "old").unwrap());
        assert!(text(&real) == "ours" && !staged.exists());
        if cfg!(windows) {
            return;
        }
        let looks = std::cell::Cell::new(0);
        put(&staged, "ours again");
        let done = replace_if(&staged, &real, |path| {
            looks.set(looks.get() + 1);
            // Saved just after the first look.
            if looks.get() == 1 {
                put(path, "theirs");
                return true;
            }
            text(path) == "ours"
        });
        assert!(!done.unwrap() && text(&real) == "theirs" && text(&staged) == "ours again");
        // Saved again, over ours, before it is put back: the last save stays.
        looks.set(0);
        let done = replace_if(&staged, &real, |_| {
            looks.set(looks.get() + 1);
            if looks.get() == 2 {
                put(&root.join("new"), "their last");
                fs::rename(root.join("new"), &real).unwrap();
            }
            looks.get() == 1
        });
        assert!(!done.unwrap() && text(&real) == "their last", "{}", text(&real));
        // Deleted before it is put back: what they saved is in our hands, and is not ours to destroy.
        looks.set(0);
        put(&staged, "ours again");
        let done = replace_if(&staged, &real, |path| {
            looks.set(looks.get() + 1);
            if looks.get() == 1 {
                put(path, "theirs");
            } else {
                fs::remove_file(&real).unwrap();
            }
            looks.get() == 1
        });
        assert!(matches!(done, Ok(false)) && !staged.exists() && text(&real) == "theirs", "{done:?}");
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
