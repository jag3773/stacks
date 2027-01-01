//! Names that stand in each other's way, and files the rules no longer see: no file leaves a folder for that.

mod common;

use common::{Device, converge, two};
use futures::executor::block_on;
use sync::{
    BucketError, SyncError,
    engine::{Ask, Engine},
    testing::Fault,
};

/// A program that runs: it looks at the log from time to time, and at everything only once an hour.
fn poll(engine: &mut Engine) {
    block_on(engine.pass(&Ask::some(Vec::new()))).unwrap();
}

fn first(device: &Device) -> Engine {
    device.clock.advance(10_000);
    let mut engine = device.engine();
    block_on(engine.pass(&Ask::everything())).unwrap();
    engine
}

#[test]
fn a_file_grown_past_the_size_is_kept_beside_one_of_the_same_letters() {
    let (mut desk, lap) = two();
    for name in ["a.txt", "A.txt", "b.txt"] {
        desk.write(name, name);
    }
    converge(&[&desk, &lap]);
    desk.rules = vec!["larger:1KB".into()];
    desk.write("a.txt", "x".repeat(2_000).as_str());
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.names(), ["A.txt", "a.txt", "b.txt"]);
}

#[test]
fn a_file_keeps_its_name_while_the_new_one_is_refused() {
    let (desk, lap) = two();
    desk.write("why.md", "because");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    desk.folder.move_file("why.md", "why?.md");
    desk.pass();
    let mut engine = first(&lap);
    for _ in 0..3 {
        poll(&mut engine);
        assert_eq!(lap.folder.names(), ["other.md", "why.md"]);
    }
    // It gets a name this disk takes: the file follows at once.
    desk.folder.move_file("why?.md", "reason.md");
    desk.pass();
    poll(&mut engine);
    assert_eq!(lap.folder.names(), ["other.md", "reason.md"]);
}

#[test]
fn a_name_the_trash_frees_is_taken_in_the_same_pass() {
    let (desk, lap) = two();
    let lap = lap.with_one_case();
    for name in ["note.md", "x", "y/in.md", "other.md"] {
        desk.write(name, name);
    }
    converge(&[&desk, &lap]);
    desk.folder.remove("note.md");
    desk.write("Note.md", "edited with its letters");
    desk.folder.remove("x");
    desk.write("x/in.md", "a folder now");
    desk.folder.remove("y/in.md");
    desk.write("y", "a file now");
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.files(), desk.folder.files());
}

/// A note that grew into a folder of its own, or the reverse. No disk does that in one move.
#[test]
fn a_file_moved_into_a_folder_of_its_name_is_followed() {
    for (from, to) in [("Plan", "Plan/Plan.md"), ("Plan/Plan.md", "Plan")] {
        let (desk, lap) = two();
        desk.write(from, "the text");
        desk.write("other.md", "other");
        converge(&[&desk, &lap]);
        desk.folder.move_file(from, to);
        desk.pass();
        lap.pass();
        assert_eq!(lap.folder.files(), desk.folder.files());
    }
}

#[test]
fn a_move_waits_for_the_one_that_frees_its_name() {
    let (desk, lap) = two();
    for name in ["x", "z", "other.md"] {
        desk.write(name, name);
    }
    converge(&[&desk, &lap]);
    desk.folder.move_file("x", "y");
    desk.folder.move_file("z", "x/z");
    desk.write("x/new", "fetched");
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.files(), desk.folder.files());
}

/// This device would keep the copy for itself, and the others see the file deleted: one of them gives way.
#[test]
fn a_file_gives_way_only_where_its_copy_is_synced() {
    let (desk, mut lap) = two();
    lap.rules = ["*", "!/Plan", "!/Plan/**"].map(String::from).to_vec();
    desk.write("Plan", "the plan");
    desk.pass();
    lap.write("Plan/x.md", "in a folder");
    for device in [&lap, &desk, &lap, &desk] {
        device.try_pass().unwrap();
    }
    let files = desk.folder.files();
    assert!(files.len() == 2 && files.values().any(|bytes| bytes == b"the plan"), "{files:?}");
    assert_eq!(lap.folder.names(), ["Plan/x.md"]);
}

/// The file gives way, and both are there on every device.
#[test]
fn a_file_and_a_folder_of_one_name_are_both_kept() {
    for file_first in [true, false] {
        let (desk, lap) = two();
        desk.write("Sub", "a file");
        lap.write("Sub/c.png", "in a folder");
        let order = if file_first { [&desk, &lap] } else { [&lap, &desk] };
        for device in order.iter().chain(&order) {
            device.try_pass().unwrap();
        }
        converge(&[&desk, &lap]);
        let files = desk.folder.files();
        assert_eq!(files.len(), 2, "{files:?}");
        assert_eq!(files["Sub/c.png"], b"in a folder");
        assert!(files.values().any(|bytes| bytes == b"a file"));
        // A third one gets the same.
        let tab = Device::join(&desk, "tab", 3);
        converge(&[&desk, &lap, &tab]);
    }
}

/// A copy's name may be one the log has and this folder does not yet: what comes there must not be written over it.
#[test]
fn a_copy_takes_no_name_another_device_used() {
    let names = {
        let (desk, lap) = two();
        desk.write("Sub", "a file");
        lap.write("Sub/c.png", "in a folder");
        lap.pass();
        desk.try_pass().unwrap();
        desk.folder.names()
    };
    let copy = names.iter().find(|name| name.contains("conflict")).unwrap();
    let (desk, lap) = two();
    desk.write("Sub", "a file");
    lap.write("Sub/c.png", "in a folder");
    lap.write(copy, "of the same name");
    lap.pass();
    desk.try_pass().unwrap();
    converge(&[&desk, &lap]);
    let files = desk.folder.files();
    assert_eq!((files.len(), files[copy].as_slice()), (3, &b"of the same name"[..]));
    assert!(files.values().any(|bytes| bytes == b"a file"));
    assert!(desk.folder.replaced().is_empty());
}

/// Saved again by its user while this device learns that it is a folder now.
#[test]
fn a_file_written_during_a_pass_gives_way_in_the_next() {
    let (desk, lap) = two();
    desk.write("Sub", "a file");
    converge(&[&desk, &lap]);
    desk.folder.remove("Sub");
    desk.write("Sub/c.png", "in a folder");
    desk.pass();
    lap.folder.remove("Sub");
    let folder = lap.folder.clone();
    lap.bucket.meanwhile(lap.bucket.calls() + 1, move || drop(folder.write("Sub", "saved again")));
    lap.try_pass().unwrap();
    converge(&[&lap, &desk]);
    let files = desk.folder.files();
    assert_eq!((files.len(), files["Sub/c.png"].as_slice()), (2, &b"in a folder"[..]));
    assert!(files.values().any(|bytes| bytes == b"saved again"));
}

#[test]
fn the_same_change_made_by_git_on_both_is_no_edit() {
    for late in [false, true] {
        let (desk, lap) = two();
        for name in ["n.md", "gone.md", "other.md"] {
            desk.write(name, "a\n");
        }
        converge(&[&desk, &lap]);
        for device in [&desk, &lap] {
            device.write("n.md", "b\n");
            device.write("gone.md", "b\n");
        }
        desk.pass();
        if !late {
            lap.pass();
        }
        desk.write("n.md", "c\n");
        desk.folder.remove("gone.md");
        desk.pass();
        lap.pass();
        converge(&[&desk, &lap]);
        assert_eq!(desk.folder.names(), ["n.md", "other.md"]);
        assert_eq!(desk.folder.text("n.md").unwrap(), "c\n");
    }
}

/// It came here by another way, and too late for the pass that reads of both its birth and its end.
#[test]
fn a_file_deleted_elsewhere_before_it_was_seen_here_goes_to_the_trash() {
    let (desk, lap) = two();
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    desk.write("a.md", "a");
    desk.pass();
    desk.folder.remove("a.md");
    desk.pass();
    lap.write("a.md", "a");
    // Written again while it is read: it waits for the next pass.
    lap.folder.before_open(lap.folder.opens() + 1, |folder| drop(folder.write("a.md", "a")));
    let report = lap.pass();
    assert_eq!(report.again, [common::path("a.md")]);
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names(), ["other.md"]);
    assert_eq!(lap.folder.trashed().len(), 1);
}

/// The user makes room while the line is down, then changes their mind.
#[test]
fn a_rule_that_came_and_went_offline_deletes_nothing() {
    let (desk, lap) = two();
    desk.write("film.mp4", "film");
    desk.write("a.md", "a");
    converge(&[&desk, &lap]);
    let offline = |device: &Device| {
        device.bucket.fault(device.bucket.calls() + 1, Fault::Before(BucketError::Refused("no".into())));
        let why = device.try_pass();
        assert_eq!(why, Err(SyncError::Bucket(BucketError::Refused("no".into()))));
    };
    let without = Device { rules: vec!["type:media".into()], ..lap.clone() };
    offline(&without);
    lap.folder.remove("film.mp4");
    offline(&without);
    offline(&lap);
    converge(&[&lap, &desk]);
    assert_eq!(lap.folder.names(), ["a.md", "film.mp4"]);
}

/// Refused its new name here, and edited under the old one: the edit does not wait for the next look at everything.
#[test]
fn a_file_that_kept_its_name_is_sent_when_it_is_edited() {
    let (desk, lap) = two();
    desk.write("why.md", "because");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    desk.folder.move_file("why.md", "why?.md");
    desk.pass();
    let mut engine = first(&lap);
    let mut told = || {
        lap.clock.advance(10_000);
        block_on(engine.pass(&Ask::some(vec![common::path("why.md")]))).unwrap()
    };
    // Saved as it was: it is the same file, and stays.
    lap.write("why.md", "because");
    told();
    assert_eq!(lap.folder.names(), ["other.md", "why.md"]);
    lap.write("why.md", "edited");
    let report = told();
    assert_eq!(report.sent, 1);
    desk.pass();
    assert_eq!(desk.folder.text("why.md").unwrap(), "edited");
}
