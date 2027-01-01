//! Another program writes, or ours is killed, between two steps of a change. The looks are in `tests/synced.rs`.

use std::{
    cell::Cell,
    fs,
    panic::{self, AssertUnwindSafe},
    time::{Duration, SystemTime},
};

use platform::scratch::TempDir;

use super::*;
use crate::fs::rename_new;

/// A process that no longer runs.
const DEAD: u32 = i32::MAX as u32 - 7;

fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

fn vault(name: &str, files: &[(&str, &str)]) -> (TempDir, Vault) {
    let root = TempDir::new(name);
    for (file, text) in files {
        fs::create_dir_all(root.join(file).parent().unwrap()).unwrap();
        fs::write(root.join(file), text).unwrap();
    }
    let vault = Vault::for_sync(&root, Rules::parse([".trash/"]).unwrap()).unwrap();
    (root, vault)
}

fn text(at: &Path) -> String {
    fs::read_to_string(at).unwrap()
}

/// Another program saves atomically.
fn save(at: &Path, text: &str) {
    let new = at.with_file_name("other");
    fs::write(&new, text).unwrap();
    fs::rename(new, at).unwrap();
}

/// Every file and folder there is, with the texts.
fn all(root: &Path) -> Vec<String> {
    let (mut all, mut dirs) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let (at, name) = (entry.path(), entry.path().strip_prefix(root).unwrap().display().to_string());
            match at.is_dir() {
                true => {
                    all.push(format!("{name}/"));
                    dirs.push(at);
                }
                false if name == ".trash/.origins" => {}
                false => all.push(format!("{name}={}", text(&at))),
            }
        }
    }
    all.sort();
    all
}

/// Answers as `holding` does with this text, after `then` has been told the number of the look.
fn look_then(wanted: &str, then: impl Fn(u32, &Path)) -> impl Fn(&Path) -> io::Result<Option<Stamp>> {
    let (looks, sum) = (Cell::new(0), sum(wanted));
    move |at| {
        looks.set(looks.get() + 1);
        let state = holding(at, &sum);
        then(looks.get(), at);
        state
    }
}

fn sum(text: &str) -> Sum {
    Sha256::digest(text).into()
}

fn staged(vault: &Vault, at: &str, text: &str) -> StagedFile {
    let mut file = vault.stage(&path(at)).unwrap();
    io::Write::write_all(&mut file, text.as_bytes()).unwrap();
    file
}

#[test]
fn a_save_after_the_last_look_is_not_lost_under_a_received_file() {
    let (root, vault) = vault("placed-late", &[("a.md", "old")]);
    let real = root.join("a.md");
    let look = look_then("old", |n, _| {
        if n == 2 {
            save(&real, "theirs")
        }
    });
    let done = staged(&vault, "a.md", "ours").place_if(Some(|at: &Path| look(at).unwrap().is_some()), 0);
    assert!(matches!(done, Err(StoreError::ChangedOnDisk(_))), "{done:?}");
    assert_eq!(all(&root), ["a.md=theirs"]);
}

#[test]
fn a_save_after_the_last_look_is_not_moved() {
    let (root, vault) = vault("moved-late", &[("a/x.md", "old")]);
    let real = root.join("a/x.md");
    let look = look_then("old", |n, _| {
        if n == 1 {
            save(&real, "theirs")
        }
    });
    let done = vault.rename_if(&path("a/x.md"), &path("b/c/y.md"), look);
    assert!(matches!(done, Err(StoreError::ChangedOnDisk(_))), "{done:?}");
    assert_eq!(all(&root), ["a/", "a/x.md=theirs"]);
    // And its name is taken again before it is given back: both stay.
    let look = look_then("theirs", |n, _| fs::write(&real, format!("save {n}")).unwrap());
    let done = vault.rename_if(&path("a/x.md"), &path("b/y.md"), look);
    assert!(matches!(done, Err(StoreError::ChangedOnDisk(_))), "{done:?}");
    assert_eq!(all(&root), ["a/", "a/x.md=save 2", "b/", "b/y.md=save 1"]);
}

#[test]
fn a_save_after_the_last_look_is_not_trashed() {
    let (root, vault) = vault("trashed-late", &[("a/x.md", "old")]);
    let real = root.join("a/x.md");
    let look = look_then("old", |n, _| {
        if n == 1 {
            save(&real, "theirs")
        }
    });
    let done = vault.trash_if(&path("a/x.md"), look);
    assert!(matches!(done, Err(StoreError::ChangedOnDisk(_))), "{done:?}");
    assert_eq!(all(&root), [".trash/", "a/", "a/x.md=theirs"]);
    let look = look_then("theirs", |n, _| fs::write(&real, format!("save {n}")).unwrap());
    assert!(vault.trash_if(&path("a/x.md"), look).is_err());
    assert_eq!(all(&root), [".trash/", ".trash/x.md=save 1", "a/", "a/x.md=save 2"]);
}

/// Stops at the look number `at`, as a kill does: nothing of the operation runs after it.
fn killed(at: u32, run: impl FnOnce(&dyn Fn(u32, &Path))) {
    let stop = move |n: u32, _: &Path| assert!(n != at, "killed, as wanted");
    assert!(panic::catch_unwind(AssertUnwindSafe(|| run(&stop))).is_err());
}

#[test]
fn a_move_or_a_deletion_cut_short_is_done_again_to_its_end() {
    let (from, to) = (path("a/x.md"), path("b/y.md"));
    for at in [1, 2] {
        let (root, vault) = vault("killed-move", &[("a/x.md", "old")]);
        killed(at, |stop| drop(vault.rename_if(&from, &to, look_then("old", stop))));
        vault.rename_holding(&from, &to, &sum("old")).unwrap();
        let files: Vec<_> = all(&root).into_iter().filter(|f| !f.ends_with('/')).collect();
        assert_eq!(files, ["b/y.md=old"]);

        let (root, vault) = self::vault("killed-trash", &[("a/x.md", "old")]);
        killed(at, |stop| drop(vault.trash_if(&from, look_then("old", stop))));
        match vault.trash_holding(&from, &sum("old")) {
            Ok(()) => assert_eq!(at, 1),
            // Nothing is there any more: what was asked.
            Err(e) => assert!(at == 2 && matches!(e, StoreError::NotFound(_)), "{e:?}"),
        }
        assert!(all(&root).contains(&".trash/x.md=old".to_string()) && !root.join("a/x.md").exists());
    }
}

/// The names of our files as if the process that made them had died.
fn die(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let name = entry.file_name().into_string().unwrap();
        if let Some(rest) = name.strip_prefix(&format!(".stacks-{}-", std::process::id())) {
            fs::rename(entry.path(), dir.join(format!(".stacks-{DEAD}-{rest}"))).unwrap();
        }
    }
}

fn age(at: &Path) {
    let date = SystemTime::now() - Duration::from_secs(3600);
    fs::File::options().write(true).open(at).unwrap().set_modified(date).unwrap();
}

/// At each step of a file received over another in a hidden folder, where the app's own cleaning does not go.
#[test]
fn a_kill_while_a_file_is_received_leaves_one_or_the_other_and_nothing_else_after_a_scan() {
    let rules = Rules::parse([".trash/", "*.tmp"]).unwrap();
    for (at, theirs, left) in [
        (0, None, &[".obsidian/", ".obsidian/a.md=old"][..]),
        (3, None, &[".obsidian/", ".obsidian/a.md=ours"]),
        (3, Some("theirs"), &[".obsidian/", ".obsidian/a 2.md=theirs", ".obsidian/a.md=ours"]),
    ] {
        let (root, vault) = vault("killed-staged", &[(".obsidian/a.md", "old")]);
        let real = root.join(".obsidian/a.md");
        let file = staged(&vault, ".obsidian/a.md", "ours");
        if at == 0 {
            age(&file.staged_at());
            std::mem::forget(file);
        } else {
            killed(at, |stop| {
                let look = look_then("old", |n, file| {
                    stop(n, file);
                    match theirs {
                        Some(theirs) if n == 2 => save(&real, theirs),
                        _ if n == 1 => {}
                        _ => return,
                    }
                    age(&real);
                });
                file.place_if(Some(|at: &Path| look(at).unwrap().is_some()), 0).ok();
            });
        }
        // While the process may run, its files are left alone, and the rules keep them out of the vault.
        assert_eq!(vault.find_files(&rules).files.len(), 1);
        assert_eq!(all(&root).len(), 3, "{:?}", all(&root));
        die(&root.join(".obsidian"));
        let found = vault.find_files(&rules);
        assert_eq!(all(&root), left);
        assert_eq!(found.files.len(), left.len() - 1, "what came back is seen at once");
        assert!(found.blind.is_empty());
    }
}

/// What a move to another disk does: a test has only one.
#[test]
fn a_file_carried_to_another_disk_is_whole_there_before_it_goes_here() {
    let (root, vault) = vault("carried", &[("a/x.md", "old"), ("b/other.md", "other")]);
    let (from, to) = (root.join("a/x.md"), root.join("b/y.md"));
    let carry = |look: &dyn Fn(&Path) -> Result<Stamp>, taken: bool| {
        carry::carry(&path("a/x.md"), &from, &root.join("b"), look, |copy| match taken {
            true => Err(io::ErrorKind::AlreadyExists.into()),
            false => rename_new(copy, &to).map(|()| to.clone()),
        })
    };
    // Another program saves before the look number `before`, or after the look number `after`.
    let look = |before: u32, after: u32| {
        let (looks, from) = (Cell::new(0), from.clone());
        move |at: &Path| {
            looks.set(looks.get() + 1);
            if looks.get() == before {
                save(&from, "theirs");
            }
            let state = holding(at, &sum("old")).map_err(|e| StoreError::from_io(&path("a/x.md"), e))?;
            if looks.get() == after {
                save(&from, "theirs");
            }
            state.ok_or_else(|| StoreError::ChangedOnDisk(path("a/x.md")))
        }
    };
    let before = all(&root);
    assert!(carry(&look(0, 0), true).is_err());
    assert_eq!(all(&root), before, "the name is taken: nothing changed");
    for late in [look(2, 0), look(0, 2)] {
        assert!(matches!(carry(&late, false), Err(StoreError::ChangedOnDisk(_))));
        assert_eq!(all(&root), ["a/", "a/x.md=theirs", "b/", "b/other.md=other"]);
        fs::write(&from, "old").unwrap();
    }
    age(&from);
    let date = from.metadata().unwrap().modified().unwrap();
    let state = carry(&look(0, 0), false).unwrap();
    assert_eq!(all(&root), ["a/", "b/", "b/other.md=other", "b/y.md=old"]);
    assert_eq!((Stamp::of(&to.metadata().unwrap()), to.metadata().unwrap().modified().unwrap()), (state, date));
    drop(vault);
}

/// Under the lock of its folder, where a note may wait to be saved.
#[test]
fn a_file_at_rest_is_read_whole_once() {
    for rests in [true, false] {
        let (root, vault) = vault("read-once", &[("film.mp4", "film"), ("x.md", "x"), ("gone.md", "gone")]);
        let looks = Cell::new(0);
        let count = |_: u32, _: &Path| looks.set(looks.get() + 1);
        for name in ["film.mp4", "x.md", "gone.md"] {
            if rests {
                age(&root.join(name));
            }
        }
        let (film, x, gone) = (look_then("film", count), look_then("x", count), look_then("gone", count));
        staged(&vault, "film.mp4", "new").place_if(Some(|at: &Path| film(at).unwrap().is_some()), 0).unwrap();
        vault.rename_if(&path("x.md"), &path("y.md"), x).unwrap();
        vault.trash_if(&path("gone.md"), gone).unwrap();
        assert_eq!(looks.get(), if rests { 3 } else { 7 });
        assert_eq!(all(&root), [".trash/", ".trash/gone.md=gone", "film.mp4=new", "y.md=x"]);
    }
}
