#![cfg(unix)]
#![allow(clippy::disallowed_methods, reason = "the tests build the folders the program is run on")]

mod common;

use std::{
    fs,
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use common::{pair, start, until};
use platform::scratch::TempDir;

#[test]
fn what_was_left_out_while_sync_was_off_is_not_deleted_elsewhere() {
    let dir = TempDir::new("sync-keep-rules");
    let (desk, server) = pair(&dir);
    desk.write("film.mp4", "film");
    desk.ok("once", &[]);
    server.ok("once", &[]);
    server.ok("rules", &["--exclude-type", "media"]);
    fs::remove_file(server.notes.join("film.mp4")).unwrap();
    server.ok("rules", &["--reset"]);
    server.ok("once", &[]);
    desk.ok("once", &[]);
    assert_eq!(desk.read("film.mp4").as_deref(), Some("film"));
    assert_eq!(server.read("film.mp4").as_deref(), Some("film"), "it is synced again");
    fs::remove_file(server.notes.join("film.mp4")).unwrap();
    server.ok("once", &[]);
    desk.ok("once", &[]);
    assert_eq!(desk.read("film.mp4"), None, "a rule of the past counts once");
}

#[test]
fn a_sync_that_runs_follows_new_rules() {
    let dir = TempDir::new("sync-keep-live");
    let (desk, server) = pair(&dir);
    let (_one, _two) = (start(&desk), start(&server));
    until("the first note arrives", || server.read("Daily/today.md").is_some());
    desk.ok("rules", &["--exclude", "Private/"]);
    std::thread::sleep(std::time::Duration::from_secs(7));
    desk.write("Private/p.md", "mine");
    desk.write("open.md", "ours");
    until("an open note arrives", || server.read("open.md").is_some());
    assert_eq!(server.read("Private/p.md"), None);
    desk.ok("rules", &["--reset"]);
    until("what is let through arrives", || server.read("Private/p.md").is_some());
}

#[test]
fn a_file_that_never_rests_is_not_passed_over() {
    let dir = TempDir::new("sync-keep-restless");
    let (desk, _) = pair(&dir);
    let log = desk.notes.join("log.bin");
    let mut file = fs::File::create(&log).unwrap();
    file.write_all(&vec![1; 8 << 20]).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while !done.load(Ordering::Relaxed) {
                file.seek(SeekFrom::Start(0)).unwrap();
                file.write_all(b"x").unwrap();
            }
        });
        let why = desk.run("once", &[]);
        let status = desk.ok("status", &[]);
        done.store(true, Ordering::Relaxed);
        let text = String::from_utf8_lossy(&why.stderr);
        assert!(!why.status.success() && text.contains("log.bin: it changes while it is read"), "{text}");
        assert!(status.contains("Waiting: 1"), "{status}");
    });
    desk.ok("once", &[]);
    assert!(desk.ok("status", &[]).contains("Waiting: 0"));
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let there = to.join(entry.file_name());
        match entry.path().is_dir() {
            true => copy(&entry.path(), &there),
            false => drop(fs::copy(entry.path(), there).unwrap()),
        }
    }
}

#[test]
fn an_older_copy_of_the_bucket_is_refused_before_anything_changes() {
    let dir = TempDir::new("sync-keep-older");
    let (desk, server) = pair(&dir);
    let old = dir.join("old");
    copy(&dir.join("bucket"), &old);
    desk.write("new.md", "new");
    desk.ok("once", &[]);
    let why = desk.fails("reconnect", &["--folder-bucket", old.to_str().unwrap()]);
    assert!(why.contains("lacks the last changes"), "{why}");
    desk.ok("once", &[]);
    server.ok("reconnect", &["--folder-bucket", old.to_str().unwrap()]);
}

#[test]
fn a_folder_away_is_left_only_when_nothing_syncs_it() {
    let dir = TempDir::new("sync-keep-away");
    let (desk, _) = pair(&dir);
    let running = start(&desk);
    until("it runs", || desk.run("once", &[]).status.code() != Some(0));
    let away = dir.join("away");
    fs::rename(&desk.notes, &away).unwrap();
    let why = desk.fails("leave", &["--yes"]);
    assert!(why.contains("another program is syncing this folder"), "{why}");
    drop(running);
    desk.ok("leave", &["--yes"]);
    fs::rename(&away, &desk.notes).unwrap();
    assert!(desk.fails("once", &[]).contains("is not synced"));
    let state = fs::read_dir(desk.home.join(common::OWN[1]).join("stacks"));
    let left = state.into_iter().flatten().flatten().any(|folder| folder.path().join("sync.sqlite").exists());
    assert!(!left, "what was remembered is forgotten");
}
