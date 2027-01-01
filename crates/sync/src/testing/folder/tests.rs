//! The folder in memory keeps every promise of `doors::Folder`: the tests of the engine stand on it.

use super::*;
use crate::{
    crypto::seal::sha256,
    doors::{Expect, Folder, Seen},
    error::FolderError,
    model::Hash,
};
use logic::sync::filter::Rules;
use std::io::{Read, Write};

fn all() -> Rules {
    Rules::parse(Vec::<String>::new()).unwrap()
}

fn rules(lines: &[&str]) -> Rules {
    Rules::parse(lines).unwrap()
}

fn place(folder: &MemoryFolder, p: &str, text: &str, expect: Expect) -> Result<Look, FolderError> {
    let mut staged = folder.stage(&path(p))?;
    staged.write_all(text.as_bytes()).unwrap();
    staged.place(expect, 5_000)
}

fn holds(text: &str) -> Hash {
    sha256(text.as_bytes())
}

fn seen(seen: &Seen) -> Vec<&str> {
    seen.files.iter().map(|(p, _)| p.as_str()).collect()
}

fn paths(names: &[&str]) -> Vec<VaultPath> {
    names.iter().map(|name| path(name)).collect()
}

#[test]
fn a_file_is_put_in_place_only_over_the_one_expected() {
    let folder = MemoryFolder::new();
    let look = place(&folder, "a/b.md", "one", Expect::Absent).unwrap();
    assert_eq!((look.size, look.mtime_ns), (3, 5_000_000_000));
    assert_eq!(folder.look(&path("a/b.md")), Ok(Some(look)));
    assert_eq!(place(&folder, "a/b.md", "two", Expect::Absent), Err(FolderError::Taken(path("a/b.md"))));
    assert_eq!(place(&folder, "a/b.md", "two", Expect::Holds(holds("x"))), Err(FolderError::Changed(path("a/b.md"))));
    assert_eq!(place(&folder, "c.md", "two", Expect::Holds(holds("x"))), Err(FolderError::Changed(path("c.md"))));
    assert_eq!(folder.text("a/b.md").unwrap(), "one");
    let next = place(&folder, "a/b.md", "two", Expect::Holds(holds("one"))).unwrap();
    assert_ne!(next.inode, look.inode, "a file put in place is a new one");
    assert_eq!(folder.replaced(), [(path("a/b.md"), b"one".to_vec())]);
    assert_eq!((folder.mutations(), folder.power().changes()), (5, 2));
}

#[test]
fn a_file_being_filled_is_out_of_sight_and_leaves_nothing() {
    let folder = MemoryFolder::new();
    let mut staged = folder.stage(&path("a.md")).unwrap();
    staged.write_all(b"half").unwrap();
    assert!(folder.scan(&all()).unwrap().files.is_empty());
    drop(staged);
    assert!(folder.files().is_empty() && folder.mutations() == 0);
    let mut staged = folder.stage(&path("a.md")).unwrap();
    folder.full(true);
    assert_eq!(staged.write_all(b"x").unwrap_err().kind(), std::io::ErrorKind::StorageFull);
}

#[test]
fn a_move_and_a_deletion_take_only_the_file_expected() {
    let folder = MemoryFolder::new();
    folder.write("a.md", "a");
    folder.write("b.md", "b");
    let (a, b, c) = (path("a.md"), path("b.md"), path("d/c.md"));
    assert_eq!(folder.rename(&a, &b, holds("a")), Err(FolderError::Taken(b.clone())));
    assert_eq!(folder.rename(&a, &c, holds("x")), Err(FolderError::Changed(a.clone())));
    assert_eq!(folder.rename(&c, &a, holds("x")), Err(FolderError::NotFound(c.clone())));
    let look = folder.look(&a).unwrap().unwrap();
    assert_eq!(folder.rename(&a, &c, holds("a")), Ok(look), "the file itself does not change");
    assert_eq!(folder.trash(&b, holds("a")), Err(FolderError::Changed(b.clone())));
    assert_eq!(folder.trash(&a, holds("a")), Err(FolderError::NotFound(a)));
    assert_eq!(folder.trash(&b, holds("b")), Ok(()));
    assert_eq!((folder.names(), folder.trashed()), (vec!["d/c.md".to_string()], vec![(b, b"b".to_vec())]));
}

#[test]
fn another_program_writes_at_the_worst_moment_and_loses_nothing() {
    let folder = MemoryFolder::new();
    folder.write("a.md", "one");
    folder.before_mutation(1, |folder| {
        folder.write("a.md", "theirs");
    });
    assert_eq!(place(&folder, "a.md", "ours", Expect::Holds(holds("one"))), Err(FolderError::Changed(path("a.md"))));
    folder.before_mutation(2, |folder| {
        folder.write("b.md", "theirs");
    });
    assert_eq!(place(&folder, "b.md", "ours", Expect::Absent), Err(FolderError::Taken(path("b.md"))));
    folder.before_open(1, |folder| assert!(folder.remove("b.md")));
    assert!(matches!(folder.open(&path("b.md")), Err(FolderError::NotFound(_))));
    assert_eq!(folder.text("a.md").unwrap(), "theirs");
}

#[test]
fn what_is_open_is_read_as_it_was() {
    let folder = MemoryFolder::new();
    folder.write("a.md", "before");
    let mut open = folder.open(&path("a.md")).unwrap();
    folder.write("a.md", "after");
    let mut text = String::new();
    open.read_to_string(&mut text).unwrap();
    assert_eq!(text, "before");
}

#[test]
fn a_write_in_place_keeps_the_file_and_moves_its_date_by_the_clock() {
    let clock = crate::testing::FakeClock::new(7_000);
    let folder = MemoryFolder::new().with_clock(Arc::new(clock.clone()));
    let look = |p: &str| folder.look(&path(p)).unwrap().unwrap();
    folder.write("a.md", "one");
    let first = look("a.md");
    assert_eq!(first.mtime_ns, 7_000_000_000);
    folder.write("a.md", "two");
    assert_eq!(look("a.md"), first, "the same moment and size: only a second reading can tell");
    clock.advance(1);
    folder.write("a.md", "two");
    assert_eq!(look("a.md").mtime_ns, 7_001_000_000);
    folder.write_at("a.md", "two", 7_000);
    assert_eq!(look("a.md"), first);
    folder.remove("a.md");
    folder.write_at("a.md", "two", 7_000);
    assert_ne!(look("a.md").inode, first.inode);
}

#[test]
fn a_scan_gives_what_the_rules_let_through() {
    let folder = MemoryFolder::new();
    for p in ["a.md", ".git/config", "x/.hidden", "x/b.tmp", "x/big.mp4"] {
        folder.write(p, "12345");
    }
    folder.skip("a link");
    let found = folder.scan(&rules(&[".git/", "*.tmp"])).unwrap();
    assert_eq!((seen(&found), found.skipped.len()), (vec!["a.md", "x/.hidden", "x/big.mp4"], 1));
    assert_eq!(seen(&folder.scan(&rules(&["larger:4B"])).unwrap()), Vec::<&str>::new());
    assert_eq!(seen(&folder.scan(&all()).unwrap()).len(), 5);
}

#[test]
fn a_look_at_some_paths_is_a_scan_of_those_only() {
    let folder = MemoryFolder::new();
    for p in ["a.md", "x/b.md", "x/y/c.md", "xy.md"] {
        folder.write(p, "1");
    }
    let look = |names: &[&str]| folder.look_at(&paths(names), &rules(&["a.md"])).unwrap();
    assert_eq!(seen(&look(&["x"])), ["x/b.md", "x/y/c.md"]);
    assert_eq!(seen(&look(&["x/b.md", "x", "none.md"])), ["x/b.md", "x/y/c.md"], "each once");
    assert!(seen(&look(&["a.md"])).is_empty() && seen(&look(&[])).is_empty());
}

#[test]
fn a_blind_folder_is_told_unless_the_rules_leave_it_out() {
    let folder = MemoryFolder::new();
    for p in ["a.md", "x/b.md", "x/y/c.md"] {
        folder.write(p, "1");
    }
    folder.blind("x", true);
    let found = folder.scan(&all()).unwrap();
    assert_eq!((seen(&found), &found.blind), (vec!["a.md"], &paths(&["x"])));
    assert_eq!(folder.look_at(&paths(&["x/y/c.md"]), &all()).unwrap().blind, paths(&["x"]));
    assert!(folder.look_at(&paths(&["a.md"]), &all()).unwrap().blind.is_empty());
    assert!(folder.scan(&rules(&["x/"])).unwrap().blind.is_empty());
    for error in [folder.look(&path("x/b.md")).err(), folder.trash(&path("x/b.md"), holds("1")).err()] {
        assert!(matches!(error, Some(FolderError::Io(..))));
    }
    folder.blind("x", false);
    assert_eq!(seen(&folder.scan(&all()).unwrap()).len(), 3);
}

#[test]
fn a_disk_of_one_case_takes_other_letters_for_the_same_name() {
    let folder = MemoryFolder::new().with_one_case();
    assert_eq!(folder.write("Notes/A.md", "a").as_str(), "Notes/A.md");
    for other in ["notes/a.md", "Notes/a.md", "notes/b.md", "notes", "Notes/A.md/x"] {
        assert_eq!(place(&folder, other, "b", Expect::Absent), Err(FolderError::Taken(path(other))), "{other}");
    }
    assert_eq!(folder.look(&path("Notes/a.md")), Ok(None), "a file answers to its own letters");
    folder.rename(&path("Notes/A.md"), &path("Notes/a.md"), holds("a")).unwrap();
    assert_eq!(folder.write("NOTES/a.md", "a").as_str(), "Notes/a.md");
    assert_eq!(folder.write("NOTES/B.md", "b").as_str(), "Notes/B.md");
    assert!(folder.rename(&path("Notes/a.md"), &path("Notes/b.md"), holds("a")).is_err());
    // The letters of a folder change for all it holds, and the move of the next one is then done already.
    folder.rename(&path("Notes/a.md"), &path("notes/a.md"), holds("a")).unwrap();
    assert_eq!(folder.names(), ["notes/B.md", "notes/a.md"]);
    folder.rename(&path("Notes/B.md"), &path("notes/B.md"), holds("b")).unwrap();
    assert_eq!(folder.names(), ["notes/B.md", "notes/a.md"]);
    // A file that goes elsewhere takes no folder along.
    folder.rename(&path("notes/a.md"), &path("other/Notes/a.md"), holds("a")).unwrap();
    assert_eq!(folder.names(), ["notes/B.md", "other/Notes/a.md"]);
}

#[test]
fn a_disk_that_tells_case_apart_holds_both() {
    let folder = MemoryFolder::new();
    for p in ["A.md", "a.md", "X/a.md", "x/a.md"] {
        place(&folder, p, p, Expect::Absent).unwrap();
    }
    assert_eq!(folder.names().len(), 4);
    // A file cannot be a folder too.
    for p in ["x", "a.md/b"] {
        assert_eq!(place(&folder, p, "", Expect::Absent), Err(FolderError::Taken(path(p))));
    }
}

#[test]
fn a_name_the_disk_cannot_hold_is_refused_before_it_is_filled() {
    let folder = MemoryFolder::new();
    folder.cannot_hold(|p| p.as_str().contains('?'));
    folder.write("a.md", "a");
    let odd = path("why?.md");
    assert!(matches!(folder.stage(&odd), Err(FolderError::CannotHold(_))));
    assert_eq!(folder.rename(&path("a.md"), &odd, holds("a")), Err(FolderError::CannotHold(odd)));
}

#[test]
fn a_folder_that_is_gone_says_so_everywhere_and_comes_back_whole() {
    let folder = MemoryFolder::new();
    folder.write("a.md", "a");
    let a = path("a.md");
    let staged = folder.stage(&path("b.md")).unwrap();
    folder.gone(true);
    assert_eq!(folder.scan(&all()), Err(FolderError::Gone));
    assert_eq!(folder.look_at(std::slice::from_ref(&a), &all()), Err(FolderError::Gone));
    assert_eq!(folder.look(&a), Err(FolderError::Gone));
    assert_eq!(folder.open(&a).err(), Some(FolderError::Gone));
    assert_eq!(folder.stage(&a).err(), Some(FolderError::Gone));
    assert_eq!(folder.trash(&a, holds("a")), Err(FolderError::Gone));
    assert_eq!(staged.place(Expect::Absent, 0), Err(FolderError::Gone));
    folder.gone(false);
    assert_eq!(folder.names(), ["a.md"]);
}

#[test]
fn after_a_kill_nothing_more_is_done() {
    let folder = MemoryFolder::new();
    folder.write("a.md", "a");
    folder.power().cut_after(1);
    let (mut started, ready) = (folder.stage(&path("d.md")).unwrap(), folder.stage(&path("c.md")).unwrap());
    place(&folder, "b.md", "b", Expect::Absent).unwrap();
    assert!(started.write_all(b"d").is_err() && ready.place(Expect::Absent, 0).is_err());
    let a = path("a.md");
    assert!(folder.trash(&a, holds("a")).is_err() && folder.rename(&a, &path("e.md"), holds("a")).is_err());
    assert!(folder.scan(&all()).is_err() && folder.look(&a).is_err() && folder.open(&a).is_err());
    assert_eq!((folder.names(), folder.trashed().len()), (vec!["a.md".to_string(), "b.md".to_string()], 0));
    folder.power().restore();
    assert_eq!(folder.trash(&a, holds("a")), Ok(()));
}
