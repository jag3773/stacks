//! Two devices at the same moment, a file that changes in the middle of a pass, and a bucket that changes behind it.

mod common;

use common::{converge, two};
use futures::executor::block_on;
use sync::{BucketError, SyncError, engine::Ask, testing::Fault};

/// Another device writes between what this one read of the log and what it adds, at each call in turn: one of them has to
/// read again.
#[test]
fn two_that_write_at_once_both_count() {
    for call in 1..12 {
        let (desk, lap) = two();
        desk.write("same.md", "a\nb\nc\n");
        converge(&[&desk, &lap]);
        desk.write("same.md", "A\nb\nc\n");
        lap.write("same.md", "a\nb\nC\n");
        desk.write("desk.png", "desk");
        lap.write("lap.png", "lap");
        let other = lap.clone();
        desk.bucket.meanwhile(desk.bucket.calls() + call, move || drop(other.pass()));
        desk.pass();
        desk.bucket.mend();
        converge(&[&desk, &lap]);
        assert_eq!(desk.folder.names(), ["desk.png", "lap.png", "same.md"], "call {call}");
        assert_eq!(desk.folder.text("same.md").unwrap(), "A\nb\nC\n", "call {call}");
    }
}

/// The user makes a file while one of the same name arrives: no problem to tell, and both are kept.
#[test]
fn a_file_made_while_another_of_its_name_arrives_is_kept() {
    for call in 1..8 {
        let (desk, lap) = two();
        desk.write("new.md", "desk");
        desk.pass();
        let other = lap.clone();
        let make = move || {
            if other.folder.read("new.md").is_none() {
                other.write("new.md", "lap");
            }
        };
        lap.bucket.meanwhile(lap.bucket.calls() + call, make);
        lap.pass();
        lap.bucket.mend();
        if lap.folder.files().values().all(|b| b != b"lap") {
            assert!(call > 3, "it arrived before anything was made");
            break;
        }
        converge(&[&desk, &lap]);
        let all: Vec<_> = desk.folder.files().into_values().collect();
        assert!(all.len() == 2 && all.contains(&b"lap".to_vec()) && all.contains(&b"desk".to_vec()), "call {call}");
    }
}

/// Someone with no key puts anything in the place of an entry. The next true one follows an entry nobody can read any
/// more: a device that went on would miss a change without a word, and its user would then write over it.
#[test]
fn an_entry_someone_overwrote_is_told_and_never_skipped() {
    let (desk, lap) = two();
    desk.write("note.md", "old");
    converge(&[&desk, &lap]);
    desk.write("note.md", "a day of work");
    desk.pass();
    let name = sync::log::key(&desk.secrets().vault, desk.state.saved().head.seq);
    desk.write("other.md", "x");
    desk.pass();
    desk.bucket.put(&name, b"anything");
    assert_eq!(lap.try_pass(), Err(SyncError::WentBack));
    lap.write("note.md", "old, and a word");
    assert_eq!(lap.try_pass(), Err(SyncError::WentBack));
    assert_eq!(desk.pass().received, 0);
    assert_eq!(desk.folder.text("note.md").unwrap(), "a day of work");
}

/// A snapshot only spares a new device the whole log. One that cannot be written, as for a list grown too large, must
/// not keep a device in the vault.
#[test]
fn a_device_is_taken_off_even_if_no_snapshot_can_be_written() {
    for nth in 1..50 {
        let (desk, lap) = two();
        let before = desk.bucket.calls();
        desk.bucket.fault(before + nth, Fault::Before(BucketError::Other("no".into())));
        let done = block_on(desk.engine().revoke(lap.engine().me()));
        let told = desk.bucket.told();
        let failed = told.get(before + nth - 1).unwrap_or_else(|| panic!("no snapshot among {told:?}"));
        if failed.starts_with("create ") && failed.contains("/snap/") {
            assert_eq!(done, Ok(()));
            return;
        }
    }
    panic!("no snapshot was written");
}

/// The vault's file is empty, and the one here is saved again just before it is replaced: the copy made of it has its
/// content in the bucket all the same.
#[test]
fn a_copy_made_beside_an_empty_file_is_whole_elsewhere() {
    let (desk, lap) = two();
    desk.write("n.md", "");
    desk.pass();
    lap.write("n.md", "the only copy");
    // The first change is the copy, the second the empty file.
    lap.folder.before_mutation(2, |folder| drop(folder.write("n.md", "edited")));
    lap.pass();
    desk.pass();
    let files = desk.folder.files();
    assert!(files.values().any(|bytes| bytes == b"the only copy"), "{files:?}");
    converge(&[&desk, &lap]);
}

/// A program that runs looks at everything once an hour only: what it writes meanwhile must not hide the gap.
#[test]
fn nothing_is_written_after_a_gap() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    converge(&[&desk, &lap]);
    let backup = desk.bucket.copy();
    desk.write("b.md", "b");
    desk.pass();
    let mut engine = desk.engine();
    desk.bucket.put_back(backup.clone());
    desk.write("c.md", "c");
    desk.clock.advance(10_000);
    let some = Ask::some(vec![common::path("c.md")]);
    assert_eq!(block_on(engine.pass(&some)), Err(SyncError::WentBack));
    let log = |keys: Vec<String>| keys.iter().filter(|key| key.contains("/log/")).count();
    assert_eq!(log(desk.bucket.keys()), log(backup.into_keys().collect()));
    assert_eq!(block_on(engine.revoke(lap.engine().me())), Err(SyncError::WentBack));
}
