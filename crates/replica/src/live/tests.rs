//! What the system says at the wrong moment: only the loop's own messages can play it.

#![allow(clippy::disallowed_methods)] // The tests play the user.

use std::{
    fs,
    thread::sleep,
    time::{Duration, Instant},
};

use platform::{config::isolate, scratch::TempDir};
use sync::bucket::s3::Place;

use super::*;
use crate::{settings::KeysIn, setup::Wish};

fn until(live: &Live, phase: &Phase) {
    let start = Instant::now();
    while live.status().phase != *phase {
        assert!(start.elapsed() < Duration::from_secs(60), "{:?}", live.status());
        sleep(Duration::from_millis(20));
    }
}

/// The user is asked about fifty files when the system loses count of the changes. What they answer is about those fifty, and
/// sync goes on after it.
#[test]
fn a_question_is_not_changed_while_it_is_asked() {
    let dir = TempDir::new("live-lost");
    let _home = isolate(&dir);
    let (notes, bucket) = (dir.join("notes"), dir.join("bucket"));
    fs::create_dir_all(&notes).unwrap();
    fs::create_dir_all(&bucket).unwrap();
    let place = Place {
        endpoint: format!("{}{}", setup::FOLDER, bucket.display()),
        bucket: String::new(),
        region: String::new(),
    };
    let wish =
        Wish { root: notes.clone(), name: "desk".into(), rules: Vec::new(), classical: false, keys: KeysIn::File };
    let settings = setup::create(&wish, place, "", "").unwrap();
    let file = |n: usize| notes.join(format!("{n}.md"));
    (0..90).for_each(|n| fs::write(file(n), n.to_string()).unwrap());
    let live = Live::start(&settings, |_| ()).unwrap();
    until(&live, &Phase::UpToDate);
    (0..50).for_each(|n| fs::remove_file(file(n)).unwrap());
    live.now(false);
    let asked = Phase::Stopped(SyncError::ManyDeletions(50));
    until(&live, &asked);
    (50..89).for_each(|n| fs::remove_file(file(n)).unwrap());
    live.send.send(Message::Seen(Seen::Lost)).unwrap();
    // The work waits for the message before it.
    futures::executor::block_on(live.with(|_| ())).unwrap();
    assert_eq!(live.status().phase, asked);
    live.now(true);
    until(&live, &Phase::Stopped(SyncError::ManyDeletions(39)));
}
