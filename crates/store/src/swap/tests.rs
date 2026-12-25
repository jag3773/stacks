//! Another program saves, or ours is killed, between two steps of an exchange.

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
