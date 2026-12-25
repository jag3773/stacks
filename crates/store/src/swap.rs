//! Putting a file in the place of one that another program may be saving. The two exchange their names, and the
//! one that comes out is looked at. For that moment the other program's file has a hidden name of ours, and the
//! process can be killed right then: the name says which files may be deleted, and `clean` gives back any other.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use logic::lang::tr;
use platform::atomic::{free_path, staged_by};
use sha2::{Digest, Sha256};

use crate::{
    fs::{exchange, rename_new, unsupported},
    stamp::Stamp,
};

/// Puts `staged` at `real`, unless what is there is not `expected`, and says whether it did. Another program may
/// save between a look and a rename, and a plain rename would destroy what it saved: so the two files change
/// places, and what comes out is looked at. Where the disk cannot do that, the gap remains. The caller deletes
/// `staged` if it is still there.
pub fn replace_if(staged: &Path, real: &Path, expected: impl Fn(&Path) -> bool) -> io::Result<bool> {
    let Ok(known) = state(real) else { return Ok(false) };
    if !expected(real) {
        return Ok(false);
    }
    let own = state(staged)?;
    let held = staged.with_file_name(Held::name(staged, &own, &known, real));
    fs::rename(staged, &held)?;
    let failed = |e| {
        fs::remove_file(&held).ok();
        Err(e)
    };
    match exchange(&held, real) {
        Err(e) if unsupported(&e) => return fs::rename(&held, real).map(|()| true).or_else(failed),
        Err(e) => return failed(e),
        Ok(()) => {}
    }
    if expected(&held) {
        fs::remove_file(&held).ok();
        return Ok(true);
    }
    put_back(&held, real, &own).map(|()| false)
}

/// The file at `held` is another program's, and goes back to `real`, where ours is. That program may save again
/// meanwhile: what then comes out is newer, and goes back too.
fn put_back(held: &Path, real: &Path, own: &Stamp) -> io::Result<()> {
    let mut placed = *own;
    // It wrote inside our file, which had nothing of its earlier save.
    let mut mixed = false;
    loop {
        let theirs = state(held)?;
        if exchange(held, real).is_err() {
            // What was there was deleted meanwhile.
            return give_back(held, real);
        }
        let out = state(held)?;
        if out == placed {
            return if mixed { give_back(held, real) } else { fs::remove_file(held) };
        }
        mixed |= placed == *own && out.inode == own.inode;
        placed = theirs;
    }
}

/// Gives a file that is not ours its name back, or that name with a number if there is one by now.
fn give_back(held: &Path, real: &Path) -> io::Result<()> {
    let part = |part: Option<&OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let mut to = real.to_path_buf();
    loop {
        match rename_new(held, &to) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let dir = real.parent().unwrap_or(Path::new(""));
                to = free_path(dir, &part(real.file_stem()), &part(real.extension()));
            }
            done => return done,
        }
    }
}

fn state(path: &Path) -> io::Result<Stamp> {
    path.symlink_metadata().map(|meta| Stamp::of(&meta))
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8].iter().map(|b| format!("{b:02x}")).collect()
}

fn sum_of(state: &Stamp) -> String {
    sum(format!("{} {} {}", state.size, state.mtime_ns, state.inode).as_bytes())
}

/// What the name of a file on its way to its place says: `.stacks-<process>-<n>-<ours>-<old>-<name>.tmp`, the state
/// of our file and of the one it replaces, and the name of that one.
pub(crate) struct Held {
    pub process: u32,
    ours: String,
    old: String,
    name: String,
}

impl Held {
    fn name(staged: &Path, own: &Stamp, old: &Stamp, real: &Path) -> String {
        let staged = staged.file_stem().unwrap_or_default().to_string_lossy();
        let name = real.file_name().unwrap_or_default().as_encoded_bytes();
        format!("{staged}-{}-{}-{}.tmp", sum_of(own), sum_of(old), sum(name))
    }

    pub fn read(file: &str) -> Option<Held> {
        let mut parts = file.strip_suffix(".tmp")?.rsplitn(4, '-');
        let mut next = || parts.next().filter(|part| part.len() == 16).map(String::from);
        let (name, old, ours) = (next()?, next()?, next()?);
        Some(Held { process: staged_by(&format!("{}.tmp", parts.next()?))?, ours, old, name })
    }

    /// Deletes the file at `path` if it is ours or the one ours replaced, and says so. Any other was saved by
    /// another program just before we were killed: it goes back beside the one that has its name.
    pub fn settle(&self, path: &Path) -> io::Result<bool> {
        let state = sum_of(&state(path)?);
        if state == self.ours || state == self.old {
            return fs::remove_file(path).map(|()| true);
        }
        let dir = path.parent().unwrap_or(Path::new(""));
        let named = |name: &OsStr| sum(name.as_encoded_bytes()) == self.name;
        let real = fs::read_dir(dir)?.flatten().map(|entry| entry.file_name()).find(|name| named(name));
        give_back(path, &real.map_or_else(|| nameless(path), |name| dir.join(name))).map(|()| false)
    }
}

/// The name of a file whose own is not known any more.
fn nameless(path: &Path) -> PathBuf {
    let pdf = fs::read(path).is_ok_and(|bytes| bytes.starts_with(b"%PDF"));
    let name = tr("Recovered file", "Fichier récupéré");
    path.with_file_name(format!("{name}.{}", if pdf { "pdf" } else { "md" }))
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use std::{cell::Cell, collections::BTreeSet, panic, time::Duration};

    use super::*;
    use crate::clean::{clean_folder_older, clean_up_older};
    use platform::scratch::TempDir;

    /// A process that no longer runs.
    const DEAD: u32 = i32::MAX as u32 - 7;

    fn text(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    /// Another program saves atomically: a new file takes the name.
    fn save(path: &Path, text: &str) {
        let new = path.with_file_name("other");
        fs::write(&new, text).unwrap();
        fs::rename(new, path).unwrap();
    }

    struct Place {
        dir: TempDir,
        staged: PathBuf,
        real: PathBuf,
    }

    fn place(name: &str) -> Place {
        let dir = TempDir::new(name);
        let (staged, real) = (dir.join(format!(".stacks-{DEAD}-0.tmp")), dir.join("a.md"));
        fs::write(&staged, "ours").unwrap();
        fs::write(&real, "old").unwrap();
        Place { dir, staged, real }
    }

    impl Place {
        /// `at_look` is told the number of each look, and says whether the file is as expected.
        fn replace(&self, at_look: impl Fn(u32) -> bool) -> io::Result<bool> {
            let looks = Cell::new(0);
            replace_if(&self.staged, &self.real, |_| {
                looks.set(looks.get() + 1);
                at_look(looks.get())
            })
        }

        fn texts(&self) -> BTreeSet<(String, String)> {
            let files = fs::read_dir(&self.dir).unwrap().flatten();
            files.map(|e| (e.file_name().into_string().unwrap(), text(&e.path()))).collect()
        }

        #[track_caller]
        fn holds(&self, files: &[(&str, &str)]) {
            let wanted = files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect();
            assert_eq!(self.texts(), wanted);
        }

        /// Stops at the look number `at`, as a kill does: nothing after it is run.
        fn killed_at(&self, at: u32, theirs: Option<&str>) {
            let killed = panic::catch_unwind(panic::AssertUnwindSafe(|| {
                self.replace(|look| {
                    if look == 1 {
                        theirs.iter().for_each(|text| save(&self.real, text));
                    }
                    assert!(look < at, "killed, as wanted");
                    true
                })
            }));
            assert!(killed.is_err());
        }
    }

    #[test]
    fn a_file_is_replaced_only_as_expected() {
        let p = place("replace-if");
        assert!(!p.replace(|_| false).unwrap());
        assert!(p.staged.exists() && text(&p.real) == "old");
        assert!(p.replace(|_| true).unwrap());
        p.holds(&[("a.md", "ours")]);
        fs::write(&p.staged, "ours").unwrap();
        fs::remove_file(&p.real).unwrap();
        assert!(!p.replace(|_| true).unwrap());
    }

    #[test]
    fn what_is_saved_at_the_last_moment_comes_back() {
        let p = place("last-moment");
        let done = p.replace(|look| {
            if look == 1 {
                save(&p.real, "theirs");
            }
            look == 1
        });
        assert!(!done.unwrap());
        p.holds(&[("a.md", "theirs")]);
    }

    #[test]
    fn of_several_saves_the_last_one_stays() {
        let p = place("several-saves");
        let done = p.replace(|look| {
            save(&p.real, if look == 1 { "theirs" } else { "their last" });
            look == 1
        });
        assert!(!done.unwrap());
        p.holds(&[("a.md", "their last")]);
    }

    /// An editor that adds a line to the file it finds, which is ours for that moment.
    #[test]
    fn an_edit_inside_our_file_does_not_cost_the_save_before_it() {
        let p = place("inside-ours");
        let done = p.replace(|look| {
            if look == 1 {
                save(&p.real, "theirs");
            } else {
                fs::write(&p.real, "ours and a line").unwrap();
            }
            look == 1
        });
        assert!(!done.unwrap());
        p.holds(&[("a 2.md", "theirs"), ("a.md", "ours and a line")]);
    }

    #[test]
    fn a_file_deleted_meanwhile_is_given_back() {
        let p = place("deleted-meanwhile");
        let done = p.replace(|look| {
            if look == 1 {
                save(&p.real, "theirs")
            } else {
                fs::remove_file(&p.real).unwrap()
            }
            look == 1
        });
        assert!(!done.unwrap());
        p.holds(&[("a.md", "theirs")]);
    }

    #[test]
    fn a_kill_between_the_exchange_and_the_look_loses_no_save() {
        let p = place("killed-exchange");
        p.killed_at(2, Some("theirs"));
        assert_eq!(text(&p.real), "ours");
        clean_up_older(&p.dir, Duration::ZERO);
        p.holds(&[("a 2.md", "theirs"), ("a.md", "ours")]);
        clean_up_older(&p.dir, Duration::ZERO);
        p.holds(&[("a 2.md", "theirs"), ("a.md", "ours")]);
    }

    #[test]
    fn a_save_whose_file_is_gone_since_the_kill_still_comes_back() {
        for (bytes, name) in [("theirs", "Fichier récupéré.md"), ("%PDF-1.7", "Fichier récupéré.pdf")] {
            let p = place("killed-renamed");
            p.killed_at(2, Some(bytes));
            fs::rename(&p.real, p.dir.join("b.md")).unwrap();
            clean_folder_older(&p.dir, Duration::ZERO);
            p.holds(&[(name, bytes), ("b.md", "ours")]);
        }
    }

    #[test]
    fn a_kill_with_nobody_else_leaves_no_copy() {
        for at in [1, 2] {
            let p = place("killed-alone");
            p.killed_at(at, None);
            clean_up_older(&p.dir, Duration::ZERO);
            p.holds(&[("a.md", if at == 1 { "old" } else { "ours" })]);
        }
    }

    #[test]
    fn only_a_name_of_ours_is_read_as_one() {
        let sums = "0123456789abcdef-0123456789abcdef-0123456789abcdef";
        assert_eq!(Held::read(&format!(".stacks-12-3-{sums}.tmp")).map(|held| held.process), Some(12));
        for name in
            [".stacks-12-3.tmp", ".stacks-12-3-a-b-c.tmp", &format!("x-{sums}.tmp"), &format!(".stacks-12-3-{sums}")]
        {
            assert!(Held::read(name).is_none(), "{name}");
        }
    }
}
