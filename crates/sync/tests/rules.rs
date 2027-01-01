//! Files left out by the rules: never sent, never fetched, and never taken for deleted.

mod common;

use common::{Device, converge, two};
use futures::executor::block_on;
use sync::{SyncError, engine::Ask, testing::MemoryBucket};

fn with(device: &mut Device, lines: &[&str]) {
    device.rules = lines.iter().map(|l| l.to_string()).collect();
}

/// Review focus 3.
#[test]
fn rules_made_narrower_then_wider_delete_nothing() {
    let (desk, mut lap) = two();
    desk.write("a.md", "a");
    desk.write("film.mp4", "film");
    desk.write("other.mp4", "other");
    converge(&[&desk, &lap]);
    let rules = lap.rules.clone();
    with(&mut lap, &["type:media"]);
    lap.pass();
    // Removed to make room, while left out.
    lap.folder.remove("film.mp4");
    lap.pass();
    desk.write("other.mp4", "other, newer");
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.text("other.mp4").unwrap(), "other", "left out: no newer one comes");
    assert_eq!(desk.folder.names().len(), 3);
    lap.rules = rules;
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.text("film.mp4").unwrap(), "film");
    assert_eq!(lap.folder.text("other.mp4").unwrap(), "other, newer");
}

#[test]
fn a_file_grown_past_the_size_is_left_out_and_not_deleted() {
    let (desk, mut lap) = two();
    with(&mut lap, &["larger:1KB"]);
    lap.write("log.txt", "short");
    converge(&[&desk, &lap]);
    lap.write("log.txt", &"long".repeat(1000));
    lap.pass();
    desk.pass();
    assert_eq!(desk.folder.text("log.txt").unwrap(), "short");
    // Changed there, and still small: there is no fetching it over the large one.
    desk.write("log.txt", "short, newer");
    desk.pass();
    lap.pass();
    assert_eq!(lap.folder.text("log.txt").unwrap().len(), 4000);
    with(&mut lap, &[]);
    lap.pass();
    desk.pass();
    let all: usize = desk.folder.files().values().map(Vec::len).sum();
    assert_eq!(all, 4000 + "short, newer".len(), "both are kept: {:?}", desk.folder.names());
}

/// Nothing is special: with no rules, everything goes.
#[test]
fn without_rules_git_and_settings_are_synced_like_the_rest() {
    let (mut desk, mut lap) = two();
    with(&mut desk, &[]);
    with(&mut lap, &[]);
    for name in [".git/HEAD", ".obsidian/app.json", ".trash/old.md", "a.tmp"] {
        desk.write(name, name);
    }
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names().len(), 4);
}

/// As a phone will: notes here, the rest listed, and read when asked for.
#[test]
fn a_device_with_notes_only_knows_and_reads_the_rest() {
    let desk = Device::first(&MemoryBucket::new());
    let mut phone = Device::join(&desk, "phone", 2);
    with(&mut phone, &["*", "!type:note"]);
    desk.write("n.md", "see ![[p.png]]");
    desk.write("p.png", "picture");
    desk.pass();
    let mut engine = phone.engine();
    futures::executor::block_on(async {
        engine.pass(&Ask::everything()).await.unwrap();
        assert_eq!(phone.folder.names(), ["n.md"]);
        let row = &engine.saved().rows[&common::path("p.png")];
        assert!(row.left_out);
        assert_eq!(engine.content(row.there().unwrap(), 1000).await.unwrap(), b"picture");
        assert!(engine.content(row.there().unwrap(), 3).await.is_err());
    });
    desk.pass();
    assert_eq!(desk.folder.names(), ["n.md", "p.png"]);
}

#[test]
fn an_empty_folder_deletes_nothing_however_few_the_files() {
    let (desk, lap) = two();
    desk.write("a.md", "one");
    desk.write("b.md", "two");
    converge(&[&desk, &lap]);

    // The disk is not mounted: its place is there, and empty.
    for name in ["a.md", "b.md"] {
        desk.folder.remove(name);
    }
    assert_eq!(desk.try_pass(), Err(SyncError::ManyDeletions(2)));
    lap.pass();
    assert_eq!(lap.folder.text("a.md").unwrap(), "one");

    // The user says it was on purpose.
    desk.clock.advance(10_000);
    block_on(desk.engine().pass(&Ask { deletions: true, ..Ask::everything() })).unwrap();
    converge(&[&desk, &lap]);
    assert!(lap.folder.names().is_empty());
}

#[test]
fn a_folder_that_cannot_be_read_stops_no_other() {
    let (desk, lap) = two();
    desk.write("Private/a.md", "one");
    desk.write("b.md", "two");
    converge(&[&desk, &lap]);
    lap.folder.blind("Private", true);
    desk.write("b.md", "two, newer");
    desk.pass();
    lap.try_pass().unwrap();
    assert_eq!(lap.folder.text("b.md").unwrap(), "two, newer");
    lap.folder.blind("Private", false);
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.text("Private/a.md").unwrap(), "one");
}

/// The copy would stay here alone, and the other device lose its text to this one's.
#[test]
fn a_conflict_whose_copy_is_left_out_is_told_and_replaces_nothing() {
    let (desk, mut lap) = two();
    with(&mut lap, &["*", "!/Plan.md"]);
    desk.write("Plan.md", "base");
    converge(&[&desk, &lap]);
    desk.write("Plan.md", "of desk");
    desk.pass();
    lap.write("Plan.md", "of lap");
    for _ in 0..2 {
        assert_eq!(lap.try_pass().unwrap().problems.len(), 1);
        desk.pass();
    }
    assert_eq!(
        (desk.folder.text("Plan.md").unwrap(), lap.folder.text("Plan.md").unwrap()),
        ("of desk".into(), "of lap".into())
    );
    assert_eq!(lap.folder.names(), ["Plan.md"]);
    // Settled by hand.
    lap.write("Plan.md", "of desk");
    converge(&[&desk, &lap]);
}

/// Too large to be seen, and never synced. The other device's file of this name is not received for nothing.
#[test]
fn a_file_the_rules_hide_keeps_its_name_to_itself() {
    let (desk, mut lap) = two();
    with(&mut lap, &["larger:1KB"]);
    lap.write("film.mp4", &"x".repeat(2_000));
    desk.write("film.mp4", "small");
    desk.pass();
    lap.pass();
    let contents = || lap.bucket.told().iter().filter(|call| call.contains("/data/")).count();
    assert_eq!(contents(), 0);
    assert_eq!(lap.pass().again, []);
    assert_eq!(lap.folder.text("film.mp4").unwrap().len(), 2_000);
    // It makes room: the other one comes.
    lap.folder.remove("film.mp4");
    lap.pass();
    assert_eq!(lap.folder.text("film.mp4").unwrap(), "small");
}
