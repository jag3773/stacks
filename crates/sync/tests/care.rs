mod common;

use common::{Device, converge, path, two};
use futures::executor::block_on;
use sync::{
    BucketError, SyncError,
    engine::Ask,
    testing::{Fault, MemoryBucket},
};

#[test]
fn one_new_file_stands_for_one_missing_file() {
    let (desk, lap) = two();
    (0..50).for_each(|n| desk.write(&format!("{n}.md"), "the same"));
    (50..90).for_each(|n| desk.write(&format!("{n}.md"), &n.to_string()));
    converge(&[&desk, &lap]);
    (0..50).for_each(|n| assert!(desk.folder.remove(&format!("{n}.md"))));
    desk.write("new.md", "the same");
    let (ask, mut engine) = (Ask::everything(), desk.engine());
    desk.clock.advance(10_000);
    assert_eq!(block_on(engine.pass(&ask)), Err(SyncError::ManyDeletions(49)));
    lap.pass();
    assert_eq!(lap.folder.names().len(), 90);
    engine.confirm_missing();
    block_on(engine.pass(&ask)).unwrap();
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names().len(), 41);
}

#[test]
fn an_edit_that_keeps_size_and_date_is_sent() {
    let (desk, lap) = two();
    desk.folder.write_at("a.md", "one", common::NOON - 60_000);
    converge(&[&desk, &lap]);
    desk.folder.write_at("a.md", "two", common::NOON - 60_000);
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.text("a.md").unwrap(), "two");
}

#[test]
fn a_file_at_rest_is_read_once() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    converge(&[&desk, &lap]);
    let opens = (desk.folder.opens(), lap.folder.opens());
    converge(&[&desk, &lap]);
    assert_eq!((desk.folder.opens(), lap.folder.opens()), opens);
}

#[test]
fn a_new_device_keeps_its_own_old_copy_beside() {
    for cut in 1..12 {
        let desk = Device::first(&MemoryBucket::new());
        for name in ["a.md", "gone.md", "same.md"] {
            desk.write(name, "one");
        }
        desk.pass();
        desk.write("a.md", "two");
        desk.folder.remove("gone.md");
        desk.pass();
        let lap = Device::join(&desk, "lap", 2);
        for name in ["a.md", "gone.md", "same.md"] {
            lap.write(name, "one");
        }
        lap.bucket.fault(lap.bucket.calls() + cut, Fault::Before(BucketError::Other("cut".into())));
        let _ = lap.try_pass();
        lap.bucket.mend();
        lap.pass();
        assert_eq!(lap.folder.text("a.md").unwrap(), "two", "cut {cut}");
        let copy = lap.folder.names().into_iter().find(|name| name.contains("conflict")).unwrap();
        assert_eq!(lap.folder.text(&copy).unwrap(), "one");
        assert!(lap.folder.read("gone.md").is_some() && lap.folder.trashed().is_empty(), "cut {cut}");
        converge(&[&desk, &lap]);
        assert_eq!(lap.folder.names().len(), 4, "cut {cut}");
    }
}

#[test]
fn a_device_that_lost_its_memory_takes_the_newer_version() {
    let (desk, lap) = two();
    desk.write("a.md", "one");
    converge(&[&desk, &lap]);
    desk.write("a.md", "two");
    desk.pass();
    lap.state.forget_everything();
    assert_eq!(lap.pass().conflicts, []);
    assert_eq!(lap.folder.text("a.md").unwrap(), "two");
}

#[test]
fn a_folder_that_cannot_be_read_is_said_until_it_can() {
    let (desk, lap) = two();
    desk.write("Shut/a.md", "a");
    converge(&[&desk, &lap]);
    desk.folder.blind("Shut", true);
    for _ in 0..2 {
        let report = desk.try_pass().unwrap();
        assert_eq!(report.problems.iter().map(|problem| &problem.path).collect::<Vec<_>>(), [&path("Shut")]);
        assert_eq!(report.again, [path("Shut")]);
    }
    desk.folder.blind("Shut", false);
    desk.pass();
}
