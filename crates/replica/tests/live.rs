//! The loop that syncs, and setting a folder up, with a folder as the bucket.

// The tests play the user, and the disk that is unplugged.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{
    fs,
    io::Write,
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

use common::{create, pair, until, wish};
use futures::executor::block_on;
use platform::{config::isolate, scratch::TempDir};
use replica::{
    live::{Live, Phase},
    settings::Settings,
    setup,
};
use sync::{SyncError, engine::Ask};

/// The answer was to the number shown: what goes missing while the bucket is away is asked about in turn.
#[test]
fn a_yes_to_some_missing_files_is_not_one_to_others() {
    let dir = TempDir::new("live-yes");
    let _home = isolate(&dir);
    let settings = create(&dir).unwrap();
    let notes = dir.join("notes");
    let file = |n: usize| notes.join(format!("{n}.md"));
    (0..90).for_each(|n| fs::write(file(n), n.to_string()).unwrap());
    let live = Live::start(&settings, |_| ()).unwrap();
    until("the files are sent", || live.status().files == 90 && live.status().phase == Phase::UpToDate);
    (0..50).for_each(|n| fs::remove_file(file(n)).unwrap());
    let asked = |n| move |live: &Live| live.status().phase == Phase::Stopped(SyncError::ManyDeletions(n));
    live.now(false);
    until("the question", || asked(50)(&live));
    fs::rename(dir.join("bucket"), dir.join("away")).unwrap();
    live.now(true);
    until("it waits", || matches!(live.status().phase, Phase::Waiting(_)));
    (50..89).for_each(|n| fs::remove_file(file(n)).unwrap());
    fs::rename(dir.join("away"), dir.join("bucket")).unwrap();
    until("the next question", || asked(39)(&live));
    live.now(true);
    until("the deletions are sent", || live.status().files == 1);
}

/// A recording under way changes each time it is read. The notes written meanwhile do not wait for it.
#[test]
fn a_file_that_never_rests_holds_up_no_other() {
    let dir = TempDir::new("live-restless");
    let _home = isolate(&dir);
    let settings = create(&dir).unwrap();
    let (notes, done) = (dir.join("notes"), AtomicBool::new(false));
    // Long to read: it changes meanwhile.
    fs::write(notes.join("rec.wav"), vec![7; 40 << 20]).unwrap();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let mut file = fs::OpenOptions::new().append(true).open(notes.join("rec.wav")).unwrap();
            while !done.load(Ordering::Relaxed) {
                file.write_all(b"sound").unwrap();
                sleep(Duration::from_millis(2));
            }
        });
        let live = Live::start(&settings, |_| ()).unwrap();
        for n in 1..=4 {
            sleep(Duration::from_secs(4));
            let start = Instant::now();
            fs::write(notes.join(format!("{n}.md")), "a note").unwrap();
            until("the note is sent", || live.status().files >= n || start.elapsed() > Duration::from_secs(20));
            let (files, took) = (live.status().files, start.elapsed());
            done.store(files < n || n == 4, Ordering::Relaxed);
            assert!(files >= n && took < Duration::from_secs(12), "note {n}: {took:?}");
        }
        until("the recording is sent once it ends", || live.status().files == 5);
    });
}

/// Half of a film came when the other device deletes it.
#[test]
fn what_was_received_of_an_unwanted_file_leaves_the_disk() {
    let dir = TempDir::new("live-unwanted");
    let _home = isolate(&dir);
    let (first, second) = pair(&dir);
    fs::write(first.root.join("film.mp4"), (0..40_u32 << 18).flat_map(u32::to_le_bytes).collect::<Vec<_>>()).unwrap();
    let (mut desk, mut lap) = (setup::open(&first).unwrap().engine, setup::open(&second).unwrap().engine);
    let brief = Ask { brief: true, ..Ask::everything() };
    block_on(desk.pass(&Ask::everything())).unwrap();
    assert!(block_on(lap.pass(&brief)).unwrap().more);
    let files = || fs::read_dir(&second.root).unwrap().count();
    assert_eq!(files(), 1);
    fs::remove_file(first.root.join("film.mp4")).unwrap();
    block_on(desk.pass(&Ask { deletions: true, ..Ask::everything() })).unwrap();
    assert!(!block_on(lap.pass(&brief)).unwrap().more);
    assert_eq!(files(), 0);
}

#[test]
fn a_folder_is_set_up_by_one_program_at_a_time() {
    let dir = TempDir::new("live-twice");
    let _home = isolate(&dir);
    let results = std::thread::scope(|scope| {
        let tries = [0, 1, 2].map(|_| scope.spawn(|| create(&dir)));
        tries.map(|one| one.join().unwrap())
    });
    let made: Vec<&Settings> = results.iter().flatten().collect();
    assert_eq!(made.len(), 1, "{results:?}");
    assert_eq!(Settings::load(&dir.join("notes")).unwrap().unwrap().vault, made[0].vault);
    drop(setup::open(made[0]).unwrap());
}

/// Each folder is a device, with keys of its own: leaving with one takes nothing from the other.
#[test]
fn two_folders_of_one_computer_can_hold_one_vault() {
    let dir = TempDir::new("live-two");
    let _home = isolate(&dir);
    let (first, second) = pair(&dir);
    let id = |settings: &Settings| setup::open(settings).unwrap().engine.me();
    assert!(first.vault == second.vault && id(&first) != id(&second));
    setup::leave(&second).unwrap();
    id(&first);
}

/// An engine beside waits for a guest while the user changes the access key, or leaves the vault.
#[test]
fn letting_a_device_in_puts_no_old_key_back() {
    let dir = TempDir::new("live-beside");
    let _home = isolate(&dir);
    let first = create(&dir).unwrap();
    for (n, leaves) in [false, true].into_iter().enumerate() {
        let other = dir.join(format!("other-{n}"));
        fs::create_dir(&other).unwrap();
        let mut host = setup::aside(&first).unwrap();
        let invitation = host.invite(first.place.clone(), None).unwrap();
        let _waiting = setup::join(wish(&other), &invitation.to_text().unwrap(), None).unwrap();
        let guest = block_on(host.asked(&invitation)).unwrap().unwrap();
        if leaves {
            setup::leave(&first).unwrap();
            assert!(block_on(host.admit(&invitation, &guest)).is_err());
            assert_eq!(secrets_kept(), 0);
        } else {
            setup::reconnect(&first, None, Some(("new".into(), "newer".into())), false).unwrap();
            block_on(host.admit(&invitation, &guest)).unwrap();
            let engine = setup::open(&first).unwrap().engine;
            assert_eq!((&*engine.secrets().access_key, &*engine.secrets().secret_key), ("new", "newer"));
            assert!(engine.secrets().trusted.len() == 2);
        }
    }
}

fn secrets_kept() -> usize {
    fs::read_dir(platform::config::secrets_dir()).map_or(0, Iterator::count)
}

#[test]
fn a_vault_that_could_not_be_made_leaves_no_keys() {
    let dir = TempDir::new("live-unmade");
    let _home = isolate(&dir);
    fs::create_dir(dir.join("bucket")).unwrap();
    // Where the folder of the vault would go.
    fs::write(dir.join("bucket/stacks"), "in the way").unwrap();
    assert!(create(&dir).is_err());
    assert_eq!(secrets_kept(), 0);
}

/// The bucket was long to answer, and the user changed the rules meanwhile.
#[test]
fn another_access_key_keeps_the_rules_of_the_moment() {
    let dir = TempDir::new("live-rekeyed");
    let _home = isolate(&dir);
    let before = create(&dir).unwrap();
    let rules = vec!["Private/".to_string()];
    Settings { rules: rules.clone(), ..before.clone() }.save().unwrap();
    setup::reconnect(&before, None, Some(("new".into(), "newer".into())), true).unwrap();
    let now = Settings::load(&before.root).unwrap().unwrap();
    assert_eq!((now.rules, now.classical), (rules, true));
}
