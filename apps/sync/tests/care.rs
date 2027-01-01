//! What `stacks-sync` refuses, or waits for, because files or keys would be lost.

#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // the tests build the folders the program is run on

mod common;

use std::fs;

use common::{Device, OWN, join, pair, start, until};
use platform::scratch::TempDir;

/// The keys and the settings of one device must not reach another, and a bucket must not be synced into itself.
#[test]
fn a_folder_that_holds_what_sync_needs_is_refused() {
    let dir = TempDir::new("sync-care-holds");
    let mut desk = Device::new(&dir, "desk");
    let inside = desk.notes.join("bucket");
    fs::create_dir_all(&inside).unwrap();
    let why = desk.fails("init", &["--folder-bucket", inside.to_str().unwrap(), "--key-file"]);
    assert!(why.contains("inside the vault"), "{why}");
    for folder in OWN {
        desk.notes = desk.home.join(folder);
        fs::create_dir_all(&desk.notes).unwrap();
        let why = desk.fails("init", &["--folder-bucket", dir.to_str().unwrap(), "--key-file"]);
        assert!(why.contains("for this computer alone"), "{folder}: {why}");
    }
}

/// Where the program runs without a session, as on a server.
#[cfg(target_os = "linux")]
#[test]
fn without_a_keychain_nothing_is_begun_and_the_way_out_is_said() {
    let dir = TempDir::new("sync-care-keychain");
    let (desk, server, bucket) = (Device::new(&dir, "desk"), Device::new(&dir, "server"), dir.join("bucket"));
    fs::create_dir_all(&bucket).unwrap();
    let place = ["--folder-bucket", bucket.to_str().unwrap()];
    let why = desk.fails("init", &place);
    assert!(why.contains("--key-file"), "{why}");
    assert_eq!(fs::read_dir(&bucket).unwrap().count(), 0, "a vault was begun");
    desk.ok("init", &[&place[..], &["--key-file"]].concat());
    // Refused before the code is even read: no other device is asked to say yes.
    fs::write(dir.join("code"), "not a code").unwrap();
    let code = format!("@{}", dir.join("code").display());
    let why = server.fails("join", &[&code]);
    assert!(why.contains("--key-file"), "{why}");
}

#[test]
fn the_last_device_is_told_what_it_erases() {
    let dir = TempDir::new("sync-care-last");
    let (desk, server) = pair(&dir);
    server.ok("leave", &[]);
    // It only forgot its keys: the others still count on it.
    desk.ok("remove-device", &["--device", "server"]);
    assert!(desk.fails("leave", &[]).contains("the only device"));
    desk.ok("once", &[]);
    desk.ok("leave", &["--yes"]);
    assert_eq!(desk.read("Daily/today.md").unwrap(), "first\n");
}

#[test]
fn a_code_on_the_command_line_is_refused() {
    let dir = TempDir::new("sync-care-code");
    let (desk, other) = (Device::new(&dir, "desk"), Device::new(&dir, "other"));
    assert!(other.fails("join", &["stacks1:abc", "--key-file"]).contains("paste it when asked"));
    assert!(desk.fails("rules", &["--exclude", "a.psd", "b.psd"]).contains("b.psd"));
}

/// At the start of a computer, its disks come one after the other.
#[test]
fn run_waits_for_the_folder_and_for_the_bucket() {
    let dir = TempDir::new("sync-care-late");
    let (desk, _) = pair(&dir);
    let (bucket, away) = (dir.join("bucket"), dir.join("away"));
    // The folder is given by a link to another disk, as `~/Notes` may be.
    let server = Device::new(&dir, "late");
    let (disk, notes) = (server.home.join("disk"), server.home.join("unplugged"));
    fs::rename(&server.notes, &disk).unwrap();
    std::os::unix::fs::symlink(&disk, &server.notes).unwrap();
    join(&desk, &server, "late");
    fs::rename(&disk, &notes).unwrap();
    fs::rename(&bucket, &away).unwrap();
    let (_one, _two) = (start(&desk), start(&server));
    std::thread::sleep(std::time::Duration::from_secs(2));
    fs::rename(&notes, &disk).unwrap();
    fs::rename(&away, &bucket).unwrap();
    until("the note arrives", || server.read("Daily/today.md").is_some());
}

/// `Media` was another disk, and is unplugged: an empty folder is left, or none. A test cannot plug one in, so what the
/// program remembers of it is written here.
#[test]
fn a_disk_unplugged_inside_the_folder_deletes_nothing() {
    let dir = TempDir::new("sync-care-disk");
    let (desk, server) = pair(&dir);
    desk.write("Media/a.png", "picture");
    desk.ok("once", &[]);
    server.ok("once", &[]);
    let places = fs::read_dir(desk.home.join(OWN[1]).join("stacks")).unwrap().flatten().map(|entry| entry.path());
    let place = places.into_iter().find(|place| place.join("sync.sqlite").exists()).unwrap();
    fs::write(place.join("sync.disks"), "Media\n").unwrap();
    fs::remove_file(desk.notes.join("Media/a.png")).unwrap();
    let done = desk.run("once", &[]);
    assert!(done.status.success());
    assert!(String::from_utf8_lossy(&done.stderr).contains("Media: its disk is not there"));
    fs::remove_dir(desk.notes.join("Media")).unwrap();
    desk.ok("once", &[]);
    server.ok("once", &[]);
    assert_eq!(server.read("Media/a.png").unwrap(), "picture");
    // What arrives for it waits: written now, the disk would hide it.
    server.write("Media/b.png", "another");
    server.ok("once", &[]);
    assert!(desk.fails("once", &[]).contains("Media/b.png"));
    // Something is there again.
    desk.write("Media/a.png", "picture");
    desk.ok("once", &[]);
    assert_eq!(desk.read("Media/b.png").unwrap(), "another");
    // A third device sees the whole vault.
    let third = Device::new(&dir, "third");
    join(&desk, &third, "third");
    third.ok("once", &[]);
    assert!(third.read("Media/a.png").is_some() && third.read("Media/b.png").is_some());
}
