//! What two people, or one on two computers, can do to the same vault.

mod common;

use common::{Device, NOON, converge, path, two};
use futures::executor::block_on;
use logic::sync::git_state::Busy;
use sync::{
    BucketError, SyncError,
    engine::{Ask, Report},
    testing::{Fault, MemoryBucket},
};

#[test]
fn one_device_alone_sends_all_it_has_and_then_nothing() {
    let desk = Device::first(&MemoryBucket::new());
    desk.write("Note.md", "hello");
    desk.write("Plans/2027.md", "");
    desk.write(".obsidian/app.json", "{}");
    assert_eq!(desk.pass().sent, 2);
    let calls = desk.bucket.calls();
    assert_eq!(desk.pass(), Report::default());
    // The head is checked, the next entry is asked for, and that is all.
    assert_eq!(desk.bucket.calls() - calls, 2, "{:?}", desk.bucket.told());
}

#[test]
fn nothing_of_the_vault_can_be_read_in_the_bucket() {
    let desk = Device::first(&MemoryBucket::new());
    desk.write("Secret plan.md", "the treasure is under the oak");
    desk.pass();
    for key in desk.bucket.keys() {
        let object = desk.bucket.object(&key).unwrap();
        for clear in ["Secret", "treasure", "desk", "md"] {
            let found = object.windows(clear.len()).any(|w| w == clear.as_bytes());
            assert!(!key.contains(clear) && (!found || clear.len() < 4), "{clear} in {key}");
        }
    }
}

#[test]
fn what_one_writes_moves_and_deletes_the_other_gets() {
    let (desk, lap) = two();
    desk.write("a.md", "one");
    desk.write("b.md", "two");
    desk.write("Photos/big.png", &"x".repeat(9 << 20));
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names(), ["Photos/big.png", "a.md", "b.md"]);

    lap.write("a.md", "one, longer");
    lap.folder.move_file("b.md", "Done/b.md");
    lap.folder.remove("Photos/big.png");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.names(), ["Done/b.md", "a.md"]);
    assert_eq!(desk.folder.text("a.md").unwrap(), "one, longer");
    // The one that was moved is not in the trash; the one that was deleted is.
    let trashed: Vec<_> = desk.folder.trashed().into_iter().map(|(p, _)| p).collect();
    assert_eq!(trashed, [path("Photos/big.png")]);
}

/// Review focus 1.
#[test]
fn changes_to_different_lines_are_merged() {
    let (desk, lap) = two();
    desk.write("n.md", "a\nb\nc\nd\n");
    converge(&[&desk, &lap]);
    desk.write("n.md", "A\nb\nc\nd\n");
    lap.write("n.md", "a\nb\nc\nD\n");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.text("n.md").unwrap(), "A\nb\nc\nD\n");
    assert_eq!(desk.folder.names(), ["n.md"]);
}

#[test]
fn changes_to_the_same_line_are_both_kept() {
    let (desk, lap) = two();
    desk.write("n.md", "a\n");
    desk.write("p.png", "0");
    converge(&[&desk, &lap]);
    for (device, text) in [(&desk, "desk\n"), (&lap, "lap\n")] {
        device.write("n.md", text);
        device.write("p.png", text);
    }
    converge(&[&desk, &lap]);
    // The laptop came second: its text keeps the name, and the one it met is beside it, under the desk's name.
    assert_eq!(desk.folder.text("n.md").unwrap(), "lap\n");
    assert_eq!(desk.folder.text("n (conflict 2027-01-01 desk).md").unwrap(), "desk\n");
    assert_eq!(desk.folder.text("p (conflict 2027-01-01 desk).png").unwrap(), "desk\n");
    assert_eq!(desk.folder.names().len(), 4);
}

#[test]
fn a_change_wins_over_a_deletion() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.write("b.md", "b");
    converge(&[&desk, &lap]);
    desk.folder.remove("a.md");
    lap.write("a.md", "a, and more");
    desk.write("b.md", "b, and more");
    lap.folder.remove("b.md");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.text("a.md").unwrap(), "a, and more");
    assert_eq!(desk.folder.text("b.md").unwrap(), "b, and more");
}

#[test]
fn a_file_taken_back_from_the_trash_stays() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    desk.folder.remove("a.md");
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names(), ["other.md"]);
    lap.write("a.md", "a");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.names(), ["a.md", "other.md"]);
}

#[test]
fn a_name_may_change_its_letters_on_a_disk_that_ignores_them() {
    let desk = Device::first(&MemoryBucket::new());
    let mut lap = Device::join(&desk, "lap", 2);
    lap.folder = lap.folder.with_one_case();
    desk.write("note.md", "a");
    converge(&[&desk, &lap]);
    desk.folder.move_file("note.md", "Note.md");
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names(), ["Note.md"]);
    lap.folder.move_file("Note.md", "NOTE.md");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.names(), ["NOTE.md"]);
}

#[test]
fn a_name_this_disk_cannot_hold_is_told_and_never_deleted() {
    let (desk, lap) = two();
    lap.folder.cannot_hold(|p| p.as_str().contains('?'));
    desk.write("why?.md", "because");
    desk.write("ok.md", "fine");
    desk.pass();
    for _ in 0..2 {
        let report = lap.try_pass().unwrap();
        assert_eq!(report.problems.len(), 1, "{report:?}");
        assert_eq!(report.problems[0].path, path("why?.md"));
    }
    assert_eq!(lap.folder.names(), ["ok.md"]);
    desk.pass();
    assert_eq!(desk.folder.names(), ["ok.md", "why?.md"]);
}

/// Another program writes between the decision and the change.
#[test]
fn what_is_written_at_the_worst_moment_is_not_lost() {
    for mine in ["a\nb\nlap\n", "lap\n"] {
        let (desk, lap) = two();
        desk.write("n.md", "a\nb\nc\n");
        converge(&[&desk, &lap]);
        desk.write("n.md", "desk\nb\nc\n");
        desk.pass();
        let mutations = lap.folder.mutations();
        lap.folder.before_mutation(mutations + 1, move |folder| {
            folder.write("n.md", mine);
        });
        lap.pass();
        converge(&[&desk, &lap]);
        let all: String = desk.folder.files().into_values().map(|b| String::from_utf8(b).unwrap()).collect();
        assert!(all.contains("desk") && all.contains("lap"), "{all}");
    }
}

/// Review focus 4.
#[test]
fn nothing_moves_while_git_works() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.pass();
    lap.write("b.md", "<<<<<<< HEAD");
    lap.folder.set_busy(Some(Busy::Merge));
    let report = lap.pass();
    assert_eq!((report.paused, report.sent, report.received), (Some(Busy::Merge), 0, 0));
    lap.write("b.md", "merged");
    lap.folder.set_busy(None);
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.text("b.md").unwrap(), "merged");
}

/// Wherever the line is cut, the yes is used for those files, and is not one to the same number of others.
#[test]
fn a_yes_is_to_the_files_that_were_counted() {
    for cut in 1..8 {
        let (desk, _) = two();
        (0..90).for_each(|n| desk.write(&format!("{n}.md"), &n.to_string()));
        desk.pass();
        desk.clock.advance(10_000);
        let (ask, mut engine) = (Ask::everything(), desk.engine());
        for n in 0..50 {
            desk.folder.remove(&format!("{n}.md"));
        }
        assert_eq!(block_on(engine.pass(&ask)), Err(SyncError::ManyDeletions(50)));
        engine.confirm_missing();
        desk.bucket.fault(desk.bucket.calls() + cut, Fault::Before(BucketError::Other("cut".into())));
        let _ = block_on(engine.pass(&ask));
        desk.bucket.mend();
        for n in 50..80 {
            desk.folder.remove(&format!("{n}.md"));
        }
        assert_eq!(block_on(engine.pass(&ask)), Err(SyncError::ManyDeletions(30)), "cut {cut}");
        // Put back in time, they are not missing.
        (50..80).for_each(|n| desk.write(&format!("{n}.md"), &n.to_string()));
        desk.clock.advance(10_000);
        block_on(engine.pass(&ask)).unwrap();
        assert_eq!(engine.saved().rows.values().filter(|row| row.there().is_some()).count(), 40, "cut {cut}");
        // Used once: the same names, lost another day, are asked about again.
        for n in 0..50 {
            desk.write(&format!("{n}.md"), &n.to_string());
        }
        desk.clock.advance(10_000);
        block_on(engine.pass(&ask)).unwrap();
        for n in 0..50 {
            desk.folder.remove(&format!("{n}.md"));
        }
        assert_eq!(block_on(engine.pass(&ask)), Err(SyncError::ManyDeletions(50)), "cut {cut}");
    }
}

#[test]
fn a_folder_that_lost_most_of_its_files_deletes_nothing_elsewhere() {
    let (desk, lap) = two();
    for n in 0..50 {
        desk.write(&format!("{n}.md"), &n.to_string());
    }
    converge(&[&desk, &lap]);
    desk.folder.gone(true);
    assert!(matches!(desk.try_pass(), Err(SyncError::Folder(_))));
    desk.folder.gone(false);
    // All moved to a folder: nothing is lost, and nothing to ask.
    for n in 0..50 {
        desk.folder.move_file(&format!("{n}.md"), &format!("Old/{n}.md"));
    }
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.trashed(), []);
    for n in 0..50 {
        desk.folder.remove(&format!("Old/{n}.md"));
    }
    assert_eq!(desk.try_pass(), Err(SyncError::ManyDeletions(50)));
    lap.pass();
    assert_eq!(lap.folder.names().len(), 50);
    let (ask, mut engine) = (Ask::everything(), desk.engine());
    assert_eq!(block_on(engine.pass(&ask)), Err(SyncError::ManyDeletions(50)));
    engine.confirm_missing();
    block_on(engine.pass(&ask)).unwrap();
    lap.pass();
    assert_eq!((lap.folder.names().len(), lap.folder.trashed().len()), (0, 50));
}

#[test]
fn a_folder_that_cannot_be_read_is_not_empty() {
    let (desk, lap) = two();
    desk.write("Shut/a.md", "a");
    converge(&[&desk, &lap]);
    desk.folder.blind("Shut", true);
    desk.try_pass().unwrap();
    lap.pass();
    assert_eq!(lap.folder.names(), ["Shut/a.md"]);
}

/// A bucket emptied, or put back to an older state, must not pass for the newest one.
#[test]
fn a_bucket_that_went_back_is_refused() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    converge(&[&desk, &lap]);
    let backup = desk.bucket.copy();
    desk.write("a.md", "b");
    converge(&[&desk, &lap]);
    desk.bucket.put_back(backup);
    assert_eq!(desk.try_pass(), Err(SyncError::WentBack));
    desk.bucket.put_back(Default::default());
    assert_eq!(lap.try_pass(), Err(SyncError::WentBack));
    assert_eq!(desk.folder.text("a.md").unwrap(), "b");
}

#[test]
fn dates_travel_with_the_files() {
    use sync::doors::Folder;
    let (desk, lap) = two();
    desk.folder.write_at("old.md", "old", NOON - 1_000_000_000);
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.look(&path("old.md")).unwrap().unwrap().mtime_ns / 1_000_000, NOON - 1_000_000_000);
}
