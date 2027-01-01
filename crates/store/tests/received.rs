//! How what other devices send is put in a vault.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{
    fs,
    io::Write,
    time::{Duration, UNIX_EPOCH},
};

use common::{path, receive, sum, synced, text};
use logic::sync::filter::Rules;
use store::StoreError;

#[test]
fn a_received_file_is_put_in_place_only_over_what_is_expected() {
    let (root, vault) = synced("sync-place", &[("a.md", "old")]);
    let changed = |done| assert!(matches!(done, Err(StoreError::ChangedOnDisk(_))), "{done:?}");
    let taken = |done| assert!(matches!(done, Err(StoreError::NameTaken(_))), "{done:?}");
    taken(receive(&vault, "a.md", "new", None, 0));
    taken(receive(&vault, "A.md", "new", None, 0));
    changed(receive(&vault, "a.md", "new", Some("other"), 0));
    changed(receive(&vault, "b/c/none.md", "new", Some("old"), 0));
    assert_eq!(common::bytes(&root).len(), 1, "nothing staged is left");
    assert!(!root.join("b").exists(), "nor a folder made for it");
    let stamp = receive(&vault, "a.md", "new", Some("old"), 1_234_567_891_011).unwrap();
    assert_eq!(vault.look(&path("a.md")).unwrap(), Some(stamp));
    assert_eq!((stamp.mtime_ns, stamp.size), (1_234_567_891_011_000_000, 3));
    let stamp = receive(&vault, "x/y/deep.md", "", None, -5_000).unwrap();
    assert_eq!(vault.look(&path("x/y/deep.md")).unwrap(), Some(stamp));
    let date = fs::metadata(root.join("x/y/deep.md")).unwrap().modified().unwrap();
    assert_eq!(date, UNIX_EPOCH - Duration::from_secs(5));
    // A date no disk holds does not stop a file.
    for ms in [i64::MAX, i64::MIN] {
        receive(&vault, &format!("{}.md", ms < 0), "x", None, ms).unwrap();
    }
    assert_eq!(vault.find_files(&Rules::parse([""; 0]).unwrap()).files.len(), 4);
}

#[test]
fn a_name_is_free_if_nothing_has_it_in_any_letters() {
    let (_dir, vault) = synced("synced-free", &[("Plan.md", ""), ("Sub/a.md", "")]);
    let free = |p: &str| vault.is_free(&path(p)).unwrap();
    assert!(free("other.md") && free("Sub/Plan.md") && free("New/Plan.md"));
    assert!(!free("plan.md") && !free("Plan.md") && !free("sub") && !free("Sub/A.md"));
}

#[test]
fn a_file_dropped_before_its_end_leaves_nothing() {
    let (root, vault) = synced("sync-drop", &[]);
    let mut file = vault.stage(&path("a/b/c.md")).unwrap();
    file.write_all(b"half").unwrap();
    assert_eq!(fs::read_dir(&*root).unwrap().count(), 1);
    drop(file);
    assert_eq!(fs::read_dir(&*root).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn a_received_file_keeps_the_permissions_of_the_one_it_replaces() {
    use std::os::unix::fs::PermissionsExt;
    let (root, vault) = synced("sync-mode", &[("a.md", "old")]);
    let set = |mode| fs::set_permissions(root.join("a.md"), fs::Permissions::from_mode(mode)).unwrap();
    let mode = || fs::metadata(root.join("a.md")).unwrap().permissions().mode() & 0o777;
    set(0o400);
    receive(&vault, "a.md", "new", Some("old"), 0).unwrap();
    assert_eq!((mode(), text(&root.join("a.md"))), (0o400, "new".into()));
    let mut file = vault.stage(&path("a.md")).unwrap();
    file.write_all(b"newer").unwrap();
    set(0o600);
    file.place(Some(&sum("new")), 0).unwrap();
    assert_eq!(mode(), 0o600);
}

#[cfg(unix)]
#[test]
fn a_name_the_disk_cannot_hold_is_told_before_anything_is_received() {
    let (root, vault) = synced("sync-long", &[("a.md", "a")]);
    // Linux counts bytes, and a Mac letters.
    let long = "é".repeat(260);
    for at in [format!("{long}.md"), format!("new/{long}.md"), format!("new/{long}/a.md")] {
        assert!(vault.stage(&path(&at)).is_err_and(|e| e.is_unholdable()), "{at}");
        assert!(vault.rename_holding(&path("a.md"), &path(&at), &sum("a")).is_err_and(|e| e.is_unholdable()));
        assert_eq!(vault.look(&path(&at)).unwrap(), None);
    }
    assert_eq!(common::bytes(&root).len(), 1);
    assert!(!root.join("new").exists());
}

/// The most memory this process ever had, in kilobytes.
#[cfg(target_os = "linux")]
fn peak() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix("VmHWM:")).unwrap();
    line.split_whitespace().next().unwrap().parse().unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn a_large_file_is_received_and_compared_without_being_held_in_memory() {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    const MB: usize = 1 << 20;
    let (root, vault) = synced("sync-large", &[]);
    let piece: Vec<u8> = (0..MB).map(|i| (i * 31 % 251) as u8).collect();
    let mut whole = Sha256::new();
    let before = peak();
    let mut file = vault.stage(&path("film.mp4")).unwrap();
    for _ in 0..100 {
        file.write_all(&piece).unwrap();
        whole.update(&piece);
    }
    file.place(None, 1_000).unwrap();
    let hash: [u8; 32] = whole.finalize().into();
    let mut small = vault.stage(&path("film.mp4")).unwrap();
    small.write_all(b"cut").unwrap();
    vault.rename_holding(&path("film.mp4"), &path("Film.mp4"), &hash).unwrap();
    vault.rename_holding(&path("Film.mp4"), &path("film.mp4"), &hash).unwrap();
    small.place(Some(&hash), 1_000).unwrap();
    assert!(peak() - before < 30 * 1024, "{} kB", peak() - before);
    assert_eq!(text(&root.join("film.mp4")), "cut");
    let mut read = String::new();
    vault.open_file(&path("film.mp4")).unwrap().read_to_string(&mut read).unwrap();
    assert_eq!(read, "cut");
}
