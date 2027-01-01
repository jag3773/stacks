//! `stacks-sync` as a user runs it: each device is a process with a home of its own, and the bucket a folder they share.

#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // the tests build the folders the program is run on

mod common;

use std::{
    fs,
    path::{Path, PathBuf},
};

use common::{Device, join, pair, start, until};
use platform::scratch::TempDir;

#[test]
fn a_vault_goes_from_one_computer_to_another_and_back() {
    let dir = TempDir::new("sync-cli-two");
    let (desk, server) = pair(&dir);
    server.ok("once", &[]);
    assert_eq!(server.read("Daily/today.md").unwrap(), "first\n");
    server.write("Daily/today.md", "first\nsecond\n");
    server.ok("once", &[]);
    desk.ok("once", &[]);
    assert_eq!(desk.read("Daily/today.md").unwrap(), "first\nsecond\n");
    let status = desk.ok("status", &[]);
    assert!(status.contains("Files: 1") && status.contains("Waiting: 0"), "{status}");
}

#[test]
fn two_that_run_follow_each_other() {
    let dir = TempDir::new("sync-cli-run");
    let (desk, server) = pair(&dir);
    let (_one, _two) = (start(&desk), start(&server));
    until("the first note arrives", || server.read("Daily/today.md").is_some());
    desk.write("new.md", "from the desk");
    until("a new note arrives", || server.read("new.md").as_deref() == Some("from the desk"));
    server.write("new.md", "from the server");
    until("an edit comes back", || desk.read("new.md").as_deref() == Some("from the server"));
    fs::remove_file(desk.notes.join("new.md")).unwrap();
    until("a deletion arrives", || server.read("new.md").is_none());
    // One program at a time in a folder.
    let busy = desk.fails("once", &[]);
    assert!(busy.contains("another program is syncing this folder"), "{busy}");
    assert!(desk.ok("status", &[]).contains("Files: 1"), "the state is read all the same");
    for command in ["reconnect", "leave"] {
        assert!(desk.fails(command, &[]).contains("another program is syncing this folder"), "{command}");
    }
    // `run` waits for its turn.
    let _three = start(&desk);
    std::thread::sleep(std::time::Duration::from_secs(1));
    desk.ok("rules", &["--exclude", "Private/"]);
    drop(_one);
    desk.write("Private/p.md", "mine");
    desk.write("late.md", "later");
    until("the next one takes over", || server.read("late.md").is_some());
    assert_eq!(server.read("Private/p.md"), None, "the rules are read when its turn comes");
}

#[test]
fn rules_are_kept_and_all_of_them_can_be_removed() {
    let dir = TempDir::new("sync-cli-rules");
    let (desk, server) = pair(&dir);
    desk.write("film.mp4", "film");
    desk.write("Drafts/a.md", "draft");
    desk.write(".obsidian/app.json", "{}");
    desk.ok("once", &[]);
    server.ok("rules", &["--exclude-type", "media", "--exclude", "Drafts/"]);
    server.ok("once", &[]);
    assert_eq!((server.read("film.mp4"), server.read("Drafts/a.md")), (None, None));
    assert!(server.ok("status", &[]).contains("Left out here: 2"));
    // For one time only.
    server.ok("once", &["--include", "Drafts/"]);
    assert_eq!(server.read("Drafts/a.md").unwrap(), "draft");
    assert!(server.ok("rules", &[]).lines().any(|line| line == "Drafts/"));
    assert_eq!(server.read(".obsidian/app.json"), None);
    // The user's own rules stay, unless they say so.
    assert_eq!(server.ok("rules", &["--no-default-excludes"]), "type:media\nDrafts/\n");
    for device in [&desk, &server] {
        assert_eq!(device.ok("rules", &["--reset", "--no-default-excludes"]), "");
        device.ok("once", &[]);
    }
    assert_eq!(server.read(".obsidian/app.json").unwrap(), "{}");
    assert_eq!(server.read("film.mp4").unwrap(), "film");
}

#[test]
fn an_empty_folder_is_asked_about() {
    let dir = TempDir::new("sync-cli-empty");
    let (desk, server) = pair(&dir);
    server.ok("once", &[]);
    fs::remove_dir_all(server.notes.join("Daily")).unwrap();
    server.fails("once", &[]);
    desk.ok("once", &[]);
    assert!(desk.read("Daily/today.md").is_some());
    server.ok("once", &["--confirm-deletions"]);
    desk.ok("once", &[]);
    assert_eq!(desk.read("Daily/today.md"), None);
}

#[test]
fn a_device_taken_off_reads_nothing_more() {
    let dir = TempDir::new("sync-cli-revoke");
    let (desk, server) = pair(&dir);
    server.ok("once", &[]);
    desk.ok("remove-device", &["--device", "server"]);
    assert!(desk.ok("devices", &[]).contains("taken off"));
    desk.write("secret.md", "after");
    desk.ok("once", &[]);
    server.fails("once", &[]);
    assert_eq!(server.read("secret.md"), None);
    // The vault goes on, and takes another device.
    let phone = Device::new(&dir, "other");
    join(&desk, &phone, "other");
    phone.ok("once", &[]);
    assert_eq!(phone.read("secret.md").unwrap(), "after");
}

#[test]
fn nothing_readable_is_in_the_bucket_and_no_key_in_the_settings() {
    let dir = TempDir::new("sync-cli-sealed");
    let (desk, _server) = pair(&dir);
    desk.write("Plans/very private name.md", "very private words");
    desk.ok("once", &[]);
    fn all(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { all(&path, found) } else { found.push(path) }
        }
    }
    let mut objects = Vec::new();
    all(&dir.join("bucket"), &mut objects);
    assert!(objects.len() > 3);
    for object in objects {
        let bytes = fs::read(&object).unwrap();
        for words in ["private", "Plans", "today", "first", "desk", "server"] {
            assert!(!bytes.windows(words.len()).any(|w| w == words.as_bytes()), "{words} in {}", object.display());
            assert!(!object.file_name().unwrap().to_string_lossy().contains(words));
        }
    }
    // Only the key file holds keys, and only its user can read it.
    use std::os::unix::fs::PermissionsExt;
    let mut files = Vec::new();
    for folder in [".config", ".local", ".cache"].map(|name| desk.home.join(name)) {
        if folder.exists() {
            all(&folder, &mut files);
        }
    }
    let secret = files.iter().filter(|f| fs::metadata(f).unwrap().permissions().mode() & 0o077 == 0).count();
    assert!(secret >= 1, "{files:?}");
}

#[test]
fn a_home_folder_is_refused() {
    let dir = TempDir::new("sync-cli-home");
    let mut desk = Device::new(&dir, "desk");
    desk.notes = desk.home.clone();
    let why = desk.fails("init", &["--folder-bucket", dir.to_str().unwrap(), "--key-file"]);
    assert!(why.contains("home folder"), "{why}");
}

#[test]
fn a_folder_is_left_with_its_files() {
    let dir = TempDir::new("sync-cli-leave");
    let (desk, _) = pair(&dir);
    assert!(desk.fails("init", &["--folder-bucket", dir.to_str().unwrap()]).contains("synced already"));
    desk.ok("leave", &[]);
    assert_eq!(desk.read("Daily/today.md").unwrap(), "first\n");
    assert!(desk.fails("once", &[]).contains("is not synced"));
}

/// The bucket is found at another address, and only if the vault is in it.
#[test]
fn a_vault_is_found_where_its_bucket_went() {
    let dir = TempDir::new("sync-cli-reconnect");
    let (desk, _) = pair(&dir);
    let (other, empty) = (dir.join("moved"), dir.join("empty"));
    fs::create_dir(&empty).unwrap();
    fs::rename(dir.join("bucket"), &other).unwrap();
    desk.fails("once", &[]);
    assert!(desk.fails("reconnect", &["--folder-bucket", empty.to_str().unwrap()]).contains("not in that bucket"));
    desk.ok("reconnect", &["--folder-bucket", other.to_str().unwrap()]);
    desk.ok("once", &[]);
}
