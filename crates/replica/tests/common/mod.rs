#![allow(dead_code, reason = "each test program uses a part of it")]
#![allow(clippy::disallowed_methods, reason = "the tests play the user")]

use std::{
    fs,
    path::Path,
    thread::sleep,
    time::{Duration, Instant},
};

use futures::executor::block_on;
use replica::{
    settings::{KeysIn, Settings},
    setup::{self, Wish},
};
use sync::{SyncError, bucket::s3::Place};

pub fn until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(60), "never happened: {what}");
        sleep(Duration::from_millis(20));
    }
}

pub fn wish(notes: &Path) -> Wish {
    Wish { root: notes.to_owned(), name: "desk".into(), rules: Vec::new(), classical: false, keys: KeysIn::File }
}

pub fn create(dir: &Path) -> Result<Settings, SyncError> {
    let (notes, bucket) = (dir.join("notes"), dir.join("bucket"));
    fs::create_dir_all(&notes).unwrap();
    fs::create_dir_all(&bucket).unwrap();
    let place = Place {
        endpoint: format!("{}{}", setup::FOLDER, bucket.display()),
        bucket: String::new(),
        region: String::new(),
    };
    setup::create(&wish(&notes), place, "", "")
}

pub fn pair(dir: &Path) -> (Settings, Settings) {
    let first = create(dir).unwrap();
    let second = dir.join("second");
    fs::create_dir(&second).unwrap();
    let mut host = setup::engine_without_memory(&first).unwrap();
    let invitation = host.invite(first.place.clone(), None).unwrap();
    let waiting = setup::join(wish(&second), &invitation.to_text().unwrap(), None).unwrap();
    let guest = block_on(host.asked(&invitation)).unwrap().unwrap();
    assert_eq!(waiting.number().unwrap().as_ref(), Some(&guest.number));
    block_on(host.admit(&invitation, &guest)).unwrap();
    (first, waiting.granted().unwrap().unwrap())
}
