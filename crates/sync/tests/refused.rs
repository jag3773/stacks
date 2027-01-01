//! Names a disk refuses for a time: the file stays under its old one, and comes as soon as what was in the way is gone.

mod common;

use common::{Device, converge, path, two};
use futures::executor::block_on;
use sync::{
    BucketError,
    engine::{Ask, Engine, Report},
    testing::Fault,
};

fn told(engine: &mut Engine, device: &Device, of: &[&str]) -> Report {
    device.clock.advance(10_000);
    block_on(engine.pass(&Ask::some(of.iter().map(|p| path(p)).collect()))).unwrap()
}

/// Its new folder cannot be read here.
#[test]
fn a_file_moved_out_of_reach_keeps_its_name() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.write("Shut/b.md", "b");
    converge(&[&desk, &lap]);
    desk.folder.move_file("a.md", "Shut/a.md");
    desk.pass();
    lap.folder.blind("Shut", true);
    for _ in 0..2 {
        let report = lap.try_pass().unwrap();
        assert!(report.trashed == 0 && lap.folder.text("a.md").is_some(), "{report:?}");
    }
    lap.folder.blind("Shut", false);
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.names(), ["Shut/a.md", "Shut/b.md"]);
    assert!(lap.folder.trashed().is_empty());
}

/// Nothing of it was to come.
#[test]
fn a_file_gone_everywhere_is_no_problem_in_a_folder_out_of_reach() {
    let (desk, lap) = two();
    desk.write("Shut/a.md", "a");
    desk.write("other.md", "other");
    desk.pass();
    desk.folder.remove("Shut/a.md");
    desk.pass();
    lap.folder.blind("Shut", true);
    assert_eq!(lap.try_pass().unwrap().problems, []);
}

/// `Plan` could not give way here, and its user does it.
#[test]
fn what_waited_behind_another_file_comes_when_that_one_moves() {
    let (desk, mut lap) = two();
    lap.rules = ["*", "!/Plan", "!/Plan/**"].map(String::from).to_vec();
    lap.write("Plan", "the plan");
    desk.write("Plan/x.md", "in a folder");
    desk.pass();
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    let report = block_on(engine.pass(&Ask::everything())).unwrap();
    assert!(!report.problems.is_empty());
    assert!(engine.is_refused(&path("Plan/x.md")));
    lap.folder.move_file("Plan", "Plan.txt");
    lap.clock.advance(10_000);
    let report = block_on(engine.pass(&Ask::some(vec![path("Plan"), path("Plan.txt")]))).unwrap();
    assert_eq!((report.received, report.problems.len()), (1, 0), "{report:?}");
    assert!(!engine.is_refused(&path("Plan/x.md")));
    assert_eq!(lap.folder.names(), ["Plan.txt", "Plan/x.md"]);
}

/// Moved twice, and refused twice.
#[test]
fn a_file_keeps_its_name_while_each_new_one_is_refused() {
    let (desk, lap) = two();
    desk.write("why.md", "because");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    for (from, to) in [("why.md", "why?.md"), ("why?.md", "reason?.md")] {
        desk.folder.move_file(from, to);
        desk.pass();
        // The program is started again each time.
        for _ in 0..2 {
            assert_eq!(lap.try_pass().unwrap().problems.len(), 1);
            assert_eq!(lap.folder.names(), ["other.md", "why.md"]);
        }
    }
    // Edited since: what is here is an old version, and goes where old versions go.
    desk.write("reason?.md", "another reason");
    desk.pass();
    let report = lap.try_pass().unwrap();
    assert_eq!((report.trashed, report.problems.len()), (1, 1), "{report:?}");
}

/// Two empty notes have the same content, and nothing else in common.
#[test]
fn a_file_deleted_elsewhere_is_not_taken_for_one_that_is_refused() {
    let (desk, lap) = two();
    for name in ["e.md", "f.md", "other.md"] {
        desk.write(name, if name == "other.md" { "other" } else { "" });
    }
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    desk.write("q?.md", "");
    desk.pass();
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    block_on(engine.pass(&Ask::everything())).unwrap();
    desk.folder.remove("e.md");
    desk.pass();
    assert_eq!(told(&mut engine, &lap, &[]).trashed, 1);
    // A look at everything tries `q?.md` again, and pairs the two.
    desk.folder.remove("f.md");
    desk.pass();
    lap.try_pass().unwrap();
    assert_eq!(lap.folder.names(), ["other.md"]);
}

/// This device has a file there that it may not read.
#[test]
fn a_file_keeps_its_name_while_another_it_cannot_read_has_the_new_one() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    desk.folder.move_file("a.md", "b.md");
    desk.pass();
    lap.write("b.md", "not yours");
    lap.folder.before_open(lap.folder.opens() + 1, |folder| folder.blind("b.md", true));
    let report = lap.try_pass().unwrap();
    assert_eq!((report.trashed, report.again.len()), (0, 1), "{report:?}");
    assert!(lap.folder.text("a.md").is_some());
}

/// A move makes the folder it goes to, and removes it if it fails: that is told as a change, and is none.
#[test]
fn what_failed_is_not_tried_again_for_what_the_try_itself_changed() {
    let (desk, lap) = two();
    desk.write("a.md", "a");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    desk.folder.move_file("a.md", "New/a?.md");
    desk.pass();
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    assert_eq!(block_on(engine.pass(&Ask::everything())).unwrap().problems.len(), 1);
    assert_eq!(told(&mut engine, &lap, &["New"]), Report::default());
    assert!(engine.is_refused(&path("New/a?.md")));
    assert_eq!(told(&mut engine, &lap, &["New/a?.md"]), Report::default());
}

/// The system may name the folder only.
#[test]
fn a_file_that_kept_its_name_is_sent_when_its_folder_is_replaced() {
    let (desk, lap) = two();
    desk.write("F/why.md", "because");
    desk.write("other.md", "other");
    converge(&[&desk, &lap]);
    lap.folder.cannot_hold(|path| path.as_str().contains('?'));
    desk.folder.move_file("F/why.md", "F/why?.md");
    desk.pass();
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    block_on(engine.pass(&Ask::everything())).unwrap();
    lap.write("F/why.md", "mine");
    assert_eq!(told(&mut engine, &lap, &["F"]).sent, 1);
}

/// The disk was full when the other's file came; its user then makes one of that name.
#[test]
fn a_file_made_where_another_could_not_come_is_settled() {
    let (desk, lap) = two();
    desk.write("F/a.png", "desk");
    desk.write("other.md", "other");
    desk.pass();
    lap.folder.full(true);
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    assert!(!block_on(engine.pass(&Ask::everything())).unwrap().problems.is_empty());
    lap.folder.full(false);
    lap.write("F/a.png", "lap");
    let report = told(&mut engine, &lap, &["F"]);
    assert_eq!(report.conflicts.len(), 1, "{report:?}");
}

/// It could not come, its user brought it another way, and then deleted it: that is a deletion like any other.
#[test]
fn a_refusal_is_over_once_the_file_is_there() {
    let (desk, lap) = two();
    desk.write("a.png", "a");
    desk.write("other.md", "other");
    desk.pass();
    lap.folder.full(true);
    let mut engine = lap.engine();
    lap.clock.advance(10_000);
    block_on(engine.pass(&Ask::everything())).unwrap();
    lap.folder.full(false);
    for name in ["a.png", "other.md"] {
        lap.write(name, name.split('.').next().unwrap());
    }
    told(&mut engine, &lap, &["a.png", "other.md"]);
    lap.folder.remove("a.png");
    assert_eq!(told(&mut engine, &lap, &["a.png"]).sent, 1);
}

/// What another device wrote while this one was failing was never tried here.
#[test]
fn a_version_that_comes_after_a_failure_is_tried() {
    for call in 1..10 {
        let (desk, lap) = two();
        desk.write("a.png", "a");
        desk.write("other.md", "other");
        converge(&[&desk, &lap]);
        desk.write("a.png", "b");
        desk.pass();
        lap.folder.full(true);
        lap.write("mine.md", "mine");
        let mut engine = lap.engine();
        let (other, disk) = (desk.clone(), lap.folder.clone());
        lap.bucket.meanwhile(lap.bucket.calls() + call, move || {
            other.write("a.png", "c");
            other.try_pass().unwrap();
            disk.full(false);
        });
        lap.clock.advance(10_000);
        block_on(engine.pass(&Ask::everything())).unwrap();
        told(&mut engine, &lap, &[]);
        assert_eq!(lap.folder.text("a.png").unwrap(), "c", "call {call}");
    }
}

/// The connection is lost right after: the report of that pass never comes.
#[test]
fn what_is_refused_is_told_even_if_the_pass_then_fails() {
    let mut cut = 0;
    for call in 1..8 {
        let (desk, lap) = two();
        desk.write("a.md", "a");
        desk.write("other.md", "other");
        converge(&[&desk, &lap]);
        lap.folder.cannot_hold(|path| path.as_str().contains('?'));
        let mut engine = lap.engine();
        block_on(engine.pass(&Ask::everything())).unwrap();
        desk.folder.move_file("a.md", "a?.md");
        desk.write("b.png", "b");
        desk.pass();
        lap.bucket.fault(lap.bucket.calls() + call, Fault::Before(BucketError::Other("cut".into())));
        lap.clock.advance(10_000);
        let first = block_on(engine.pass(&Ask::some(Vec::new())));
        lap.bucket.mend();
        if first.is_err() {
            cut += 1;
            assert_eq!(told(&mut engine, &lap, &[]).problems.len(), 1, "call {call}");
        }
    }
    assert!(cut > 1, "{cut}");
}
