//! The power is cut after each change in turn. The next run must complete the work, lose nothing and keep nothing twice.

mod common;

use common::{Device, converge, two};

/// What each device does while apart; then `first` is sent, and the other one is killed at every step of catching up.
fn killed_everywhere(prepare: impl Fn(&Device, &Device), check: impl Fn(&Device)) {
    let run = |cut: Option<usize>| {
        let (desk, lap) = two();
        desk.write("same.md", "a\nb\nc\n");
        desk.write("clash.md", "x\n");
        desk.write("gone.md", "gone");
        desk.write("moved.md", "moved");
        desk.write("edited.png", "0");
        converge(&[&desk, &lap]);
        prepare(&desk, &lap);
        desk.pass();
        let before = lap.power.changes();
        match cut {
            Some(cut) => {
                lap.power.cut_after(cut);
                lap.try_pass().expect_err("the power was cut");
                lap.power.restore();
            }
            None => drop(lap.pass()),
        }
        let steps = lap.power.changes() - before;
        converge(&[&desk, &lap]);
        check(&desk);
        (steps, desk.folder.files())
    };
    let (steps, whole) = run(None);
    assert!(steps > 15, "{steps}");
    for cut in 0..steps {
        let (_, files) = run(Some(cut));
        assert_eq!(files, whole, "killed after step {cut} of {steps}");
    }
}

/// Review focus 2.
#[test]
fn a_device_killed_at_any_step_completes_the_work() {
    killed_everywhere(
        |desk, lap| {
            desk.write("same.md", "A\nb\nc\n");
            lap.write("same.md", "a\nb\nC\n");
            desk.write("clash.md", "desk\n");
            lap.write("clash.md", "lap\n");
            desk.folder.remove("gone.md");
            desk.folder.move_file("moved.md", "Sub/moved.md");
            desk.write("edited.png", "1");
            desk.write("new.md", "new");
            lap.write("mine.md", "mine");
            lap.folder.move_file("edited.png", "renamed.png");
        },
        |desk| {
            assert_eq!(desk.folder.text("same.md").unwrap(), "A\nb\nC\n");
            assert_eq!(desk.folder.text("clash.md").unwrap(), "lap\n");
            assert_eq!(desk.folder.text("clash (conflict 2027-01-01 desk).md").unwrap(), "desk\n");
            assert_eq!(desk.folder.names().iter().filter(|n| n.contains("conflict")).count(), 1);
        },
    );
}

/// Review focus 8, with a file of five pieces.
#[test]
fn a_large_file_cut_off_goes_on_from_the_piece_it_had() {
    use std::collections::BTreeSet;
    let desk = Device::first(&sync::testing::MemoryBucket::new());
    let large: Vec<u8> = (0..40 << 20).map(|i: u32| (i / 7_000_000 * 31 + i % 251) as u8).collect();
    desk.folder.write("film.mp4", &large);
    let data = |device: &Device| device.bucket.keys().into_iter().filter(|k| k.contains("/data/")).count();
    // The state, the contents: enough for some pieces to be there and written down.
    desk.power.cut_after(6);
    desk.try_pass().unwrap_err();
    desk.power.restore();
    let had: BTreeSet<_> = desk.state.saved().sent.iter().map(|p| p.object).collect();
    assert!(!had.is_empty());
    desk.pass();
    let used: BTreeSet<_> =
        desk.state.saved().rows[&common::path("film.mp4")].there().unwrap().pieces.iter().map(|p| p.object).collect();
    assert!(had.is_subset(&used), "a piece that had arrived was sent again");
    assert!(data(&desk) <= used.len() + 4, "no more is lost than what was on its way");
    let lap = Device::join(&desk, "lap", 2);
    converge(&[&desk, &lap]);
    assert_eq!(lap.folder.read("film.mp4").unwrap(), large);
}

/// Review focus 9.
#[test]
fn a_device_that_lost_its_memory_deletes_nothing_and_keeps_nothing_twice() {
    let (desk, lap) = two();
    for (name, text) in [("a.md", "a"), ("b.md", "b"), ("c.md", "c"), ("d.md", "d")] {
        desk.write(name, text);
    }
    converge(&[&desk, &lap]);
    desk.write("a.md", "a, newer");
    desk.folder.remove("b.md");
    desk.pass();
    lap.state.forget_everything();
    // Deleted here while nothing was remembered: it comes back, as no one can tell.
    lap.folder.remove("c.md");
    lap.write("d.md", "d, mine");
    converge(&[&desk, &lap]);
    assert_eq!(desk.folder.text("a.md").unwrap(), "a, newer");
    // Which of the two is newer is not known either: the vault's keeps the name, and both are there.
    assert_eq!(desk.folder.text("d.md").unwrap(), "d");
    assert_eq!(desk.folder.text("d (conflict 2027-01-01 lap).md").unwrap(), "d, mine");
    assert_eq!(desk.folder.names(), ["a.md", "c.md", "d (conflict 2027-01-01 lap).md", "d.md"]);
}

/// The entry was written and the answer lost, at each step where that can be: what is typed next is not a conflict with
/// oneself.
#[test]
fn an_entry_whose_answer_was_lost_is_known_again() {
    use sync::{BucketError, testing::Fault};
    let mut came = 0;
    for call in 0..8 {
        let (desk, lap) = two();
        desk.write("same.md", "one\n");
        desk.write("photo.png", "1");
        desk.write("gone.md", "gone");
        converge(&[&desk, &lap]);
        desk.write("same.md", "two\n");
        desk.write("photo.png", "2");
        desk.folder.remove("gone.md");
        desk.bucket.fault(desk.bucket.calls() + 1 + call, Fault::After(BucketError::Other("the line was cut".into())));
        came += usize::from(desk.try_pass().is_err());
        desk.bucket.mend();
        desk.write("same.md", "three\n");
        desk.write("photo.png", "3");
        desk.write("gone.md", "back");
        converge(&[&desk, &lap]);
        assert_eq!(lap.folder.names(), ["gone.md", "photo.png", "same.md"], "call {call}");
        let text = |name| lap.folder.text(name).unwrap();
        assert_eq!([text("same.md"), text("photo.png"), text("gone.md")], ["three\n", "3", "back"], "call {call}");
    }
    assert!(came >= 3, "{came}");
}
