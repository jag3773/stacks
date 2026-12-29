//! What the functions inherited from Bref must not do any more: hang on a pipe, take a note they cannot
//! read for an empty one, mix line endings, leave files behind.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

use std::{fs, io, path::Path, time::Duration};

use platform::scratch::TempDir;
use store::{
    clean::{clean_up, clean_up_older},
    vault::{capture, import, rescan, rescan_full},
};

#[test]
fn a_note_that_is_not_text_is_not_an_empty_one() {
    let root = TempDir::new("not-text");
    fs::write(root.join("empty.md"), "").unwrap();
    fs::write(root.join("latin.md"), b"caf\xe9").unwrap();
    let (notes, _, _, unreadable) = rescan_full(&root, &[]);
    assert_eq!(notes.len(), 2);
    assert_eq!(unreadable, [(root.join("latin.md"), io::ErrorKind::InvalidData)]);
    // Said again by a rescan that has nothing to read, then no more once the note is text.
    assert_eq!(rescan_full(&root, &notes).3.len(), 1);
    fs::write(root.join("latin.md"), "café").unwrap();
    let (notes, _, _, unreadable) = rescan_full(&root, &notes);
    assert!(unreadable.is_empty() && notes.iter().any(|n| n.text() == Some("café")));
}

#[cfg(unix)]
#[test]
fn a_pipe_does_not_stop_the_scan() {
    let root = TempDir::new("pipe");
    fs::write(root.join("a.md"), "a").unwrap();
    assert!(std::process::Command::new("mkfifo").arg(root.join("x.md")).status().unwrap().success());
    let (done, finished) = std::sync::mpsc::channel();
    let folder = root.to_path_buf();
    std::thread::spawn(move || {
        let notes = rescan(&folder, &[]).0.len();
        capture(&folder, "x", "a line").ok();
        done.send(notes).unwrap();
    });
    assert_eq!(finished.recv_timeout(Duration::from_secs(20)).expect("the scan ends"), 1);
}

#[cfg(unix)]
#[test]
fn a_linked_note_follows_what_it_points_to() {
    let (root, outside) = (TempDir::new("linked"), TempDir::new("linked-out"));
    fs::write(outside.join("real.md"), "old").unwrap();
    std::os::unix::fs::symlink(outside.join("real.md"), root.join("link.md")).unwrap();
    std::os::unix::fs::symlink(root.join("nowhere.md"), root.join("dangling.md")).unwrap();
    let (notes, ..) = rescan(&root, &[]);
    assert_eq!(notes.len(), 1);
    let before = store::vault::fingerprint(&root);
    fs::write(outside.join("real.md"), "new").unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(5);
    fs::File::options().write(true).open(outside.join("real.md")).unwrap().set_modified(later).unwrap();
    assert_ne!(store::vault::fingerprint(&root), before);
    assert_eq!(rescan(&root, &notes).0[0].text(), Some("new"));
}

#[test]
fn a_captured_line_ends_as_the_note_does() {
    let root = TempDir::new("capture-crlf");
    let note = root.join("day.md");
    for (was, now) in [
        ("# day\r\n\r\n- a\r\n", "# day\r\n\r\n- a\r\n- b\r\n"),
        ("# day\r\n- a", "# day\r\n- a\r\n- b\r\n"),
        ("# day\n- a", "# day\n- a\n- b\n"),
        ("", "\n- b\n"),
    ] {
        fs::write(&note, was).unwrap();
        capture(&root, "day", "b").unwrap();
        assert_eq!(fs::read_to_string(&note).unwrap(), now, "{was:?}");
    }
}

/// A process number that runs nowhere: above what Linux and macOS give.
const DEAD: u32 = i32::MAX as u32 - 7;

#[cfg(unix)]
#[test]
fn only_our_own_abandoned_files_are_removed() {
    let root = TempDir::new("clean");
    fs::create_dir_all(root.join("Folder/.trash")).unwrap();
    fs::create_dir_all(root.join(".trash")).unwrap();
    fs::create_dir_all(root.join(".obsidian")).unwrap();
    let (dead, own) = (DEAD, std::process::id());
    let ours = [
        format!(".stacks-{dead}-0.tmp"),
        format!("Folder/.stacks-{dead}-12.tmp"),
        format!(".trash/.stacks-{dead}-1.tmp"),
    ];
    let others = [
        format!(".stacks-{own}-0.tmp"),
        format!("stacks-{dead}-0.tmp"),
        format!(".stacks-{dead}-0.tmp.md"),
        format!(".stacks-{dead}-x.tmp"),
        format!(".obsidian/.stacks-{dead}-0.tmp"),
        ".stacks-icons".to_string(),
        "note.tmp".to_string(),
    ];
    for name in ours.iter().chain(&others) {
        fs::write(root.join(name), "x").unwrap();
    }
    fs::create_dir(root.join(format!(".stacks-{dead}-9.tmp"))).unwrap();
    // Just written: another machine may be at it.
    assert_eq!(clean_up(&root), 0);
    assert_eq!(clean_up_older(&root, Duration::ZERO), 3);
    let there = |name: &String| root.join(name).exists();
    assert!(!ours.iter().any(there) && others.iter().all(there));
    assert!(root.join(format!(".stacks-{dead}-9.tmp")).is_dir());
}

#[test]
fn an_import_leaves_nothing_hidden_behind() {
    let (root, outside) = (TempDir::new("import-left"), TempDir::new("import-from"));
    fs::write(outside.join("a.pdf"), "pdf").unwrap();
    let (done, problems) = import(&[outside.join("a.pdf")], &root);
    assert!(done.len() == 1 && problems.is_empty());
    let hidden =
        |dir: &Path| fs::read_dir(dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with('.'));
    assert!(!hidden(&root));
}
