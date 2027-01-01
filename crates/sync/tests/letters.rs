//! Folders that change their letters, seen from a disk that ignores them: the disk renames the whole folder with the
//! first of its files.

mod common;

use common::{Device, converge, two};
use futures::executor::block_on;
use sync::engine::Ask;

/// Both hold `files`, each with its name for a text. The disk of `lap` takes `a` and `A` for one letter.
fn start(files: &[&str]) -> (Device, Device) {
    let (desk, lap) = two();
    let lap = lap.with_one_case();
    for name in files {
        desk.write(name, &format!("{name}\n"));
    }
    converge(&[&desk, &lap]);
    (desk, lap)
}

fn moved(device: &Device, files: &[(&str, &str)]) {
    for (from, to) in files {
        device.folder.move_file(from, to);
    }
}

fn agree(desk: &Device, lap: &Device) -> Vec<(String, String)> {
    for device in [lap, desk, lap, desk] {
        device.try_pass().unwrap();
    }
    converge(&[desk, lap]);
    desk.folder.files().into_iter().map(|(name, bytes)| (name, String::from_utf8(bytes).unwrap())).collect()
}

fn is(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(name, text)| (name.to_string(), text.to_string())).collect()
}

#[test]
fn a_folder_that_changes_its_letters_makes_no_copy() {
    let (desk, lap) = start(&["notes/a.md", "notes/b.md", "notes/c.md"]);
    moved(&desk, &[("notes/a.md", "Notes/a.md"), ("notes/b.md", "Notes/b.md"), ("notes/c.md", "Notes/c.md")]);
    desk.write("Notes/b.md", "edited\n");
    desk.pass();
    let all = is(&[("Notes/a.md", "notes/a.md\n"), ("Notes/b.md", "edited\n"), ("Notes/c.md", "notes/c.md\n")]);
    assert_eq!(agree(&desk, &lap), all);
}

#[test]
fn what_was_written_here_meanwhile_is_kept_and_sent() {
    let (desk, lap) = start(&["notes/a.md", "notes/b.md"]);
    moved(&desk, &[("notes/a.md", "Notes/a.md"), ("notes/b.md", "Notes/b.md")]);
    desk.pass();
    lap.write("notes/b.md", "written on lap\n");
    assert_eq!(agree(&desk, &lap), is(&[("Notes/a.md", "notes/a.md\n"), ("Notes/b.md", "written on lap\n")]));
}

#[test]
fn a_new_file_of_each_device_in_the_folder_is_kept() {
    let (desk, lap) = start(&["notes/a.md"]);
    moved(&desk, &[("notes/a.md", "Notes/a.md")]);
    desk.write("Notes/new.md", "of desk\n");
    desk.pass();
    lap.write("notes/new.md", "of lap\n");
    lap.write("notes/own.md", "own\n");
    let files = agree(&desk, &lap);
    assert_eq!(files.len(), 4, "{files:?}");
    for text in ["of desk\n", "of lap\n", "own\n"] {
        assert!(files.iter().any(|(_, found)| found == text), "{text} {files:?}");
    }
}

#[test]
fn a_file_deleted_from_the_folder_does_not_come_back() {
    let (desk, lap) = start(&["notes/a.md", "notes/b.md"]);
    moved(&desk, &[("notes/a.md", "Notes/a.md")]);
    desk.folder.remove("notes/b.md");
    desk.pass();
    assert_eq!(agree(&desk, &lap), is(&[("Notes/a.md", "notes/a.md\n")]));
}

/// A program that runs looks only at what it is told of. The disk tells of nothing here.
#[test]
fn a_program_that_runs_sees_the_whole_folder_change() {
    let (desk, lap) = start(&["notes/a.md", "notes/b.md", "notes/c.md"]);
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    block_on(engine.pass(&Ask::everything())).unwrap();
    moved(&desk, &[("notes/a.md", "Notes/a.md"), ("notes/c.md", "Notes/c.md")]);
    desk.folder.remove("notes/b.md");
    desk.pass();
    let mut paths = Vec::new();
    for _ in 0..3 {
        paths = block_on(engine.pass(&Ask::some(paths))).unwrap().again;
    }
    assert_eq!(agree(&desk, &lap), is(&[("Notes/a.md", "notes/a.md\n"), ("Notes/c.md", "notes/c.md\n")]));
}

#[test]
fn an_outer_folder_takes_all_it_holds_with_it() {
    for edited_here in [false, true] {
        let (desk, lap) = start(&["n/s/a.md", "n/b.md"]);
        moved(&desk, &[("n/s/a.md", "N/s/a.md"), ("n/b.md", "N/b.md")]);
        if !edited_here {
            desk.write("N/b.md", "edited\n");
        }
        desk.pass();
        if edited_here {
            lap.write("n/b.md", "edited\n");
        }
        assert_eq!(agree(&desk, &lap), is(&[("N/b.md", "edited\n"), ("N/s/a.md", "n/s/a.md\n")]));
    }
}

#[test]
fn a_kill_at_any_moment_makes_no_copy() {
    for cut in 0..16 {
        let (desk, lap) = start(&["notes/a.md", "notes/b.md", "notes/c.md"]);
        moved(&desk, &[("notes/a.md", "Notes/a.md"), ("notes/b.md", "Notes/b.md"), ("notes/c.md", "Notes/c.md")]);
        desk.write("Notes/b.md", "edited\n");
        desk.pass();
        lap.power.cut_after(cut);
        let _ = lap.try_pass();
        lap.power.restore();
        let all = is(&[("Notes/a.md", "notes/a.md\n"), ("Notes/b.md", "edited\n"), ("Notes/c.md", "notes/c.md\n")]);
        assert_eq!(agree(&desk, &lap), all, "cut {cut}");
    }
}

/// Two names that go round: `A.md` is now `b.md`, and `B.md` is now `a.md`.
#[test]
fn names_that_pass_from_one_to_the_other_are_followed() {
    let (desk, lap) = start(&["A.md", "B.md", "1.md", "2.md", "3.md"]);
    moved(&desk, &[("A.md", "b.md"), ("B.md", "a.md"), ("3.md", "4.md"), ("2.md", "3.MD"), ("1.md", "2.MD")]);
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.files(), desk.folder.files());
}

/// A copy's name in other letters is taken, where the disk or the app takes both for one: the next name is used.
#[test]
fn a_copy_takes_no_name_that_exists_in_other_letters() {
    let conflict = |taken: Option<&str>| {
        let (desk, lap) = two();
        let lap = lap.with_one_case();
        desk.write("note.md", "base");
        converge(&[&desk, &lap]);
        if let Some(name) = taken {
            lap.write(name, "an older copy");
        }
        desk.write("note.md", "of desk");
        desk.pass();
        lap.write("note.md", "of lap");
        converge(&[&lap, &desk]);
        desk.folder.names()
    };
    let names = conflict(None);
    assert_eq!(names.len(), 2);
    let copy = names.iter().find(|name| name.contains("conflict")).unwrap();
    assert_eq!(conflict(Some(&copy.replace("note", "Note"))).len(), 3);
}
