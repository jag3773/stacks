mod common;

use common::{Device, two};
use futures::executor::block_on;
use sync::{
    BucketError, SyncError,
    engine::{Ask, Engine, Report},
    testing::Fault,
};

fn film(megabytes: u32, seed: u32) -> Vec<u8> {
    (0..megabytes << 20).map(|n| ((n ^ seed).wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

fn brief(engine: &mut Engine, paths: Option<Vec<logic::path::VaultPath>>) -> Result<Report, SyncError> {
    block_on(engine.pass(&Ask { brief: true, paths, ..Ask::default() }))
}

fn reads(device: &Device) -> usize {
    device.bucket.told().iter().filter(|call| call.starts_with("read ") && call.contains("/data/")).count()
}

#[test]
fn a_large_file_goes_on_from_where_it_was_cut() {
    let (desk, lap) = two();
    let film = film(48, 0);
    desk.folder.write("film.mp4", &film);
    desk.write("a.md", "small");
    desk.pass();
    lap.write("mine.md", "mine");
    lap.clock.advance(10_000);
    let (mut engine, mut passes) = (lap.engine(), 0);
    while lap.folder.read("film.mp4").is_none() {
        let call = lap.bucket.calls() + 9;
        lap.bucket.fault(call, Fault::Before(BucketError::Other("the line was cut".into())));
        let _ = brief(&mut engine, None);
        lap.bucket.mend();
        passes += 1;
        assert!(passes < 20, "{:?}", lap.bucket.told().split_off(call - 9));
    }
    assert!(passes > 1);
    assert!(lap.folder.read("film.mp4").unwrap() == film);
    desk.pass();
    assert_eq!(desk.folder.text("mine.md").unwrap(), "mine");
    let pieces = reads(&lap);
    assert!(pieces < 6 + 2 * passes, "{pieces} reads: a piece received is not asked for again");
}

#[test]
fn what_is_written_during_a_long_download_is_sent_before_its_end() {
    let (desk, lap) = two();
    let film = film(40, 0);
    desk.folder.write("film.mp4", &film);
    desk.pass();
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    let report = block_on(engine.pass(&Ask { brief: true, ..Ask::everything() })).unwrap();
    assert!(report.more && lap.folder.names().is_empty());
    lap.write("mine.md", "mine");
    let paths = vec![common::path("mine.md")];
    let calls = lap.bucket.calls();
    let report = block_on(engine.pass(&Ask::some(paths))).unwrap();
    assert!(report.sent == 1 && !report.more && lap.folder.read("film.mp4").unwrap() == film);
    let told = lap.bucket.told().split_off(calls);
    let sent = told.iter().rposition(|call| call.starts_with("create ")).unwrap();
    let received = told.iter().position(|call| call.starts_with("read ") && call.contains("/data/")).unwrap();
    assert!(sent < received, "{told:?}");
}

#[test]
fn two_large_files_come_one_after_the_other() {
    let (desk, lap) = two();
    let (talk, film) = (film(40, 1), film(40, 2));
    desk.folder.write("talk.key", &talk);
    desk.folder.write("film.mp4", &film);
    desk.pass();
    lap.write("talk.key/index.md", "a");
    lap.clock.advance(10_000);
    let (mut engine, mut passes) = (lap.engine(), 1);
    let mut report = brief(&mut engine, None).unwrap();
    while report.more {
        report = brief(&mut engine, Some(Vec::new())).unwrap();
        passes += 1;
        assert!(passes < 10, "they take turns for ever");
    }
    assert!(passes >= 4, "{passes}");
    assert!(reads(&lap) <= 12, "{} reads: what was received is not asked for again", reads(&lap));
    let files = lap.folder.files();
    assert!(files.len() == 3 && files.values().any(|f| *f == talk) && files["film.mp4"] == film);
}

#[test]
fn a_small_copy_in_between_takes_nothing_from_a_large_file() {
    let (desk, lap) = two();
    desk.write("a.txt", "base");
    desk.pass();
    lap.pass();
    desk.folder.write("film.mp4", film(40, 0));
    desk.pass();
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    assert!(brief(&mut engine, None).unwrap().more);
    let before = reads(&lap);
    desk.folder.write("a film.mp4", film(33, 7));
    desk.write("a.txt", "of desk");
    desk.pass();
    lap.write("a.txt", "of lap");
    lap.clock.advance(10_000);
    let mut report = brief(&mut engine, Some(vec![common::path("a.txt")])).unwrap();
    assert_eq!(report.conflicts.len(), 1);
    while report.more {
        report = brief(&mut engine, Some(Vec::new())).unwrap();
    }
    assert!(lap.folder.read("film.mp4").is_some());
    assert!(reads(&lap) - before <= 9, "{} reads", reads(&lap) - before);
}

#[test]
fn a_line_that_gives_up_is_asked_for_less() {
    let (desk, lap) = two();
    desk.folder.write("film.mp4", film(48, 0));
    desk.pass();
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    brief(&mut engine, Some(Vec::new())).unwrap();
    let before = reads(&lap);
    lap.bucket.fault(lap.bucket.calls() + 2, Fault::Before(BucketError::Other("too slow".into())));
    let failed = brief(&mut engine, Some(Vec::new()));
    lap.bucket.mend();
    assert!(failed.is_err());
    let after = reads(&lap);
    assert!(brief(&mut engine, Some(Vec::new())).unwrap().more, "{before} {after}");
    assert_eq!(reads(&lap) - after, 1);
}

#[test]
fn a_yes_to_many_deletions_outlives_a_slice() {
    let (desk, lap) = two();
    (0..1_300).for_each(|n| lap.write(&format!("{n}.md"), &n.to_string()));
    lap.pass();
    desk.folder.write("film.mp4", film(40, 0));
    desk.pass();
    for n in 0..1_200 {
        lap.folder.remove(&format!("{n}.md"));
    }
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    assert_eq!(brief(&mut engine, None), Err(SyncError::ManyDeletions(1_200)));
    engine.confirm_missing();
    let mut report = brief(&mut engine, None).unwrap();
    while report.more {
        report = brief(&mut engine, Some(Vec::new())).unwrap();
    }
    desk.pass();
    assert_eq!(desk.folder.names().len(), 101);
}

#[test]
fn a_large_file_starts_again_after_a_full_disk() {
    let (desk, lap) = two();
    let film = film(40, 0);
    desk.folder.write("film.mp4", &film);
    desk.pass();
    lap.clock.advance(10_000);
    let mut engine = lap.engine();
    assert!(brief(&mut engine, None).unwrap().more);
    lap.folder.full(true);
    assert_eq!(brief(&mut engine, Some(Vec::new())).unwrap().problems.len(), 1);
    lap.folder.full(false);
    let report = block_on(engine.pass(&Ask::everything())).unwrap();
    assert_eq!(report.problems, []);
    assert!(lap.folder.read("film.mp4").unwrap() == film);
}
