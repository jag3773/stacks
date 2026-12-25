//! The changes the watcher reports: each leaves the index as a whole refresh would.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{Setup, path, paths, same_dump, setup, small, write};
use store::Index;

/// The index says what a new one would.
#[track_caller]
fn is_current(s: &Setup, index: &Index) {
    let cache = platform::scratch::TempDir::new("fresh");
    let fresh = Index::open(&s.vault, &cache).unwrap();
    same_dump(&index.dump(), &fresh.dump(), "");
}

#[test]
fn files_created_changed_and_removed() {
    let s = setup("apply-files");
    let mut index = s.index();
    write(&s.root, "New/Deep/Note.md", "# Note\n[[Pier]] #fresh\n");
    index.apply(&[path("New/Deep/Note.md")]).unwrap();
    assert_eq!(index.backlinks(&path("Pier.md")).iter().filter(|l| l.from == path("New/Deep/Note.md")).count(), 1);
    assert!(paths(&index.folders()).contains(&"New/Deep"), "its folders come with it");
    is_current(&s, &index);
    write(&s.root, "Pier.md", "# Pier\n[[Welcome]]\n");
    write(&s.root, "photo.png", "png");
    index.apply(&[path("Pier.md"), path("photo.png"), path("Pier.md")]).unwrap();
    assert_eq!(index.outgoing(&path("Pier.md")).len(), 1);
    is_current(&s, &index);
    fs::remove_file(s.root.join("Pier.md")).unwrap();
    index.apply(&[path("Pier.md"), path("never/was.md")]).unwrap();
    assert!(index.note(&path("Pier.md")).is_none());
    assert!(index.unresolved().iter().any(|l| l.target == "Pier"));
    assert!(index.search("Planks", 9).is_empty());
    is_current(&s, &index);
}

#[test]
fn folders_moved_and_removed() {
    let s = setup("apply-folders");
    let mut index = s.index();
    fs::rename(s.root.join("Projects"), s.root.join("Work")).unwrap();
    index.apply(&[path("Projects"), path("Work")]).unwrap();
    assert_eq!(index.in_folder(&path("Work")).len(), 5);
    assert!(index.in_folder(&path("Projects")).is_empty());
    is_current(&s, &index);
    // A name that begins like the folder is not in it.
    write(&s.root, "Work2.md", "x");
    write(&s.root, "Work-b/x.md", "x");
    index.apply(&[path("Work2.md"), path("Work-b")]).unwrap();
    fs::remove_dir_all(s.root.join("Work")).unwrap();
    index.apply(&[path("Work/Index.md"), path("Work")]).unwrap();
    assert!(index.note(&path("Work2.md")).is_some() && index.note(&path("Work-b/x.md")).is_some());
    is_current(&s, &index);
    // A file takes the place of a folder, and back.
    fs::remove_dir_all(s.root.join("Work-b")).unwrap();
    write(&s.root, "Work-b", "a file");
    index.apply(&[path("Work-b")]).unwrap();
    is_current(&s, &index);
    fs::remove_file(s.root.join("Work-b")).unwrap();
    write(&s.root, "Work-b/y.md", "y");
    index.apply(&[path("Work-b/y.md")]).unwrap();
    is_current(&s, &index);
    // Only the file is told of, and its folder went too.
    write(&s.root, "far/away/z.md", "z");
    index.apply(&[path("far/away/z.md")]).unwrap();
    fs::remove_dir_all(s.root.join("far")).unwrap();
    index.apply(&[path("far/away/z.md")]).unwrap();
    is_current(&s, &index);
}

#[test]
fn hidden_files_and_the_trash_stay_out() {
    let s = setup("apply-hidden");
    let mut index = s.index();
    let before = index.dump();
    write(&s.root, ".obsidian/plugins/x.md", "x");
    index.apply(&[path(".obsidian/plugins/x.md"), path(".obsidian")]).unwrap();
    assert_eq!(index.dump(), before);
    s.vault.trash(&path("Pier.md")).unwrap();
    index.apply(&[path("Pier.md"), path(".trash/Pier.md")]).unwrap();
    is_current(&s, &index);
}

#[cfg(unix)]
#[test]
fn links_to_folders_are_followed_as_a_refresh_does() {
    let outside = platform::scratch::TempDir::new("apply-out");
    write(&outside, "far.md", "# Far\n[[near]]");
    let s = small("apply-links", &[("near.md", "[[far]]"), ("real/in.md", "x")]);
    let mut index = s.index();
    std::os::unix::fs::symlink(&*outside, s.root.join("shared")).unwrap();
    std::os::unix::fs::symlink(s.root.join("real"), s.root.join("again")).unwrap();
    index.apply(&[path("shared"), path("again")]).unwrap();
    assert_eq!(paths(&index.in_folder(&path(""))), ["near.md", "real/in.md", "shared/far.md"]);
    is_current(&s, &index);
    write(&outside, "deep/new.md", "new");
    index.apply(&[path("shared/deep/new.md")]).unwrap();
    assert!(index.note(&path("shared/deep/new.md")).is_some());
    is_current(&s, &index);
    fs::remove_file(s.root.join("shared")).unwrap();
    index.apply(&[path("shared")]).unwrap();
    assert_eq!(index.notes().len(), 2);
    is_current(&s, &index);
}

#[cfg(unix)]
#[test]
fn a_permission_given_back_is_seen() {
    use std::os::unix::fs::PermissionsExt;
    let s = small("apply-denied", &[("a.md", "# A\nwords"), ("b.md", "b")]);
    let mode = |m| fs::set_permissions(s.root.join("a.md"), fs::Permissions::from_mode(m)).unwrap();
    mode(0o000);
    if fs::read(s.root.join("a.md")).is_ok() {
        return eprintln!("permissions are not enforced here (root?): skipped");
    }
    let mut index = s.index();
    assert_eq!(index.note(&path("a.md")).unwrap().state, store::index::State::Denied);
    mode(0o644);
    index.refresh().unwrap();
    assert_eq!(index.note(&path("a.md")).unwrap().title, "A");
}
