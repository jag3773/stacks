//! `Vault`: writes that say what they expect, names that are refused, places nothing may write in.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{fs, io::ErrorKind, path::Path};

use common::{path, paths, small, write};
use platform::scratch::TempDir;
use store::{Expect, Profile, ScanPolicy, StoreError, Vault, Verdict};

#[test]
fn a_file_changed_by_somebody_else_is_not_overwritten() {
    let s = small("expect", &[("a.md", "one")]);
    let note = path("a.md");
    s.vault.write_expecting(&note, b"two", Expect::Content(b"one")).unwrap();
    // Same size, written by another program.
    write(&s.root, "b.md", "oth");
    fs::rename(s.root.join("b.md"), s.root.join("a.md")).unwrap();
    let refused = s.vault.write_expecting(&note, b"new", Expect::Content(b"two"));
    assert!(matches!(refused, Err(StoreError::ChangedOnDisk(p)) if p == note));
    assert_eq!(s.vault.read_text(&note).unwrap(), "oth");
    // Removed meanwhile: that is a change too, and the note does not come back by itself.
    fs::remove_file(s.root.join("a.md")).unwrap();
    assert!(matches!(s.vault.write_expecting(&note, b"x", Expect::Content(b"two")), Err(StoreError::ChangedOnDisk(_))));
    assert!(!s.vault.exists(&note));
    s.vault.write_expecting(&note, b"back", Expect::Absent).unwrap();
    assert!(matches!(s.vault.write_expecting(&note, b"x", Expect::Absent), Err(StoreError::NameTaken(_))));
    assert_eq!(fs::read_dir(&*s.root).unwrap().count(), 1, "nothing staged is left");
}

/// Two saves in a row may leave a file with the size, date and number of the one that was read: the clock of a
/// disk goes by steps of some milliseconds, and a number that is free is used again.
#[test]
fn a_change_that_only_the_content_shows_is_not_overwritten() {
    let s = small("same-state", &[("a.md", "one")]);
    let (note, file) = (path("a.md"), s.root.join("a.md"));
    let read = s.vault.stamp(&note).unwrap();
    let date = fs::metadata(&file).unwrap().modified().unwrap();
    fs::write(&file, "oth").unwrap();
    fs::File::options().write(true).open(&file).unwrap().set_modified(date).unwrap();
    assert_eq!(s.vault.stamp(&note).unwrap(), read);
    let refused = s.vault.write_expecting(&note, b"new", Expect::Content(b"one"));
    assert!(matches!(refused, Err(StoreError::ChangedOnDisk(_))), "{refused:?}");
    assert_eq!(s.vault.read_text(&note).unwrap(), "oth");
}

#[test]
fn a_taken_name_is_refused_in_any_letters() {
    let s = small("taken", &[("Cafe\u{301}.md", "first"), ("b.md", "b"), ("dir/x.md", "x")]);
    for name in ["Caf\u{e9}.md", "CAF\u{c9}.md", "B.md", "DIR"] {
        assert!(matches!(s.vault.create(&path(name), b"x"), Err(StoreError::NameTaken(_))), "{name}");
    }
    assert!(matches!(s.vault.rename(&path("b.md"), &path("caf\u{e9}.md")), Err(StoreError::NameTaken(_))));
    assert!(matches!(s.vault.write(&path("B.md"), b"x"), Err(StoreError::NameTaken(_)) | Ok(())));
    assert_eq!(s.vault.read_text(&path("Caf\u{e9}.md")).unwrap(), "first");
    // Its own name in other letters, a new folder, a missing file.
    s.vault.rename(&path("dir/x.md"), &path("dir/X.md")).unwrap();
    s.vault.rename(&path("dir/X.md"), &path("new/deep/y.md")).unwrap();
    assert_eq!(s.vault.read(&path("new/deep/y.md")).unwrap(), b"x");
    assert!(matches!(s.vault.rename(&path("gone.md"), &path("c.md")), Err(StoreError::NotFound(_))));
    // The spelling of the disk is kept by a write.
    s.vault.write(&path("Caf\u{e9}.md"), b"second").unwrap();
    assert_eq!(s.vault.absolute(&path("Caf\u{e9}.md")), s.root.join("Cafe\u{301}.md"));
    assert!(s.root.join("Cafe\u{301}.md").exists());
}

#[test]
fn nothing_is_written_under_dot_obsidian() {
    let s = small("obsidian", &[(".obsidian/app.json", "{}"), ("sub/.obsidian/app.json", "{}"), ("a.md", "a")]);
    for name in
        [".obsidian/app.json", ".obsidian/new.json", ".Obsidian/app.json", "sub/.obsidian/app.json", ".obsidian"]
    {
        let p = path(name);
        assert!(matches!(s.vault.write(&p, b"x"), Err(StoreError::Outside(_))), "{name}");
        assert!(matches!(s.vault.create(&p, b"x"), Err(StoreError::Outside(_))), "{name}");
        assert!(matches!(s.vault.trash(&p), Err(StoreError::Outside(_))), "{name}");
        assert!(matches!(s.vault.rename(&p, &path("b.json")), Err(StoreError::Outside(_))), "{name}");
        assert!(matches!(s.vault.rename(&path("a.md"), &p), Err(StoreError::Outside(_))), "{name}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(s.root.join(".obsidian"), s.root.join("settings")).unwrap();
        assert!(matches!(s.vault.write(&path("settings/app.json"), b"x"), Err(StoreError::Outside(_))));
    }
    assert_eq!(s.vault.read(&path(".obsidian/app.json")).unwrap(), b"{}");
    assert_eq!(fs::read_dir(s.root.join(".obsidian")).unwrap().count(), 1);
    // Other hidden folders are the app's.
    s.vault.write(&path(".stacks/library.json"), b"{}").unwrap();
    assert!(matches!(s.vault.write(&path(""), b"x"), Err(StoreError::Outside(_))));
}

#[cfg(unix)]
#[test]
fn what_a_link_takes_out_of_the_vault_is_written_only_if_it_is_scanned() {
    use std::os::unix::fs::symlink;
    let (root, outside) = (TempDir::new("links"), TempDir::new("links-out"));
    write(&outside, "far.md", "far");
    symlink(&*outside, root.join("shared")).unwrap();
    symlink(outside.join("far.md"), root.join("one.md")).unwrap();
    let vault = |profile| Vault::with_policy(&root, ScanPolicy::new(profile)).unwrap();
    for name in ["shared/far.md", "shared/new.md", "shared/deep/new.md", "one.md"] {
        assert!(matches!(vault(Profile::Folders).write(&path(name), b"x"), Err(StoreError::Outside(_))), "{name}");
    }
    let notes = vault(Profile::Notes);
    assert_eq!(paths(&notes.files(&path("")).unwrap()), ["one.md", "shared/far.md"]);
    notes.write(&path("one.md"), b"through").unwrap();
    assert_eq!(fs::read(outside.join("far.md")).unwrap(), b"through");
    assert!(root.join("one.md").symlink_metadata().unwrap().is_symlink());
    notes.create(&path("shared/deep/new.md"), b"x").unwrap();
    assert!(outside.join("deep/new.md").exists());
}

#[test]
fn text_is_told_from_the_rest() {
    let s = small("text", &[("a.md", "\u{feff}é\r\n"), ("dir/x.md", "")]);
    write(&s.root, "latin.md", b"\xe9");
    write(&s.root, "zero.md", b"a\0");
    assert_eq!(s.vault.read_text(&path("a.md")).unwrap(), "\u{feff}é\r\n");
    for name in ["latin.md", "zero.md"] {
        assert!(matches!(s.vault.read_text(&path(name)), Err(StoreError::NotText(_))), "{name}");
        assert!(s.vault.read(&path(name)).is_ok());
    }
    assert!(matches!(s.vault.read(&path("dir")), Err(StoreError::NotAFile(_))));
    assert!(matches!(s.vault.read(&path("none.md")), Err(StoreError::NotFound(_))));
    assert!(matches!(Vault::open(Path::new("/no/such/vault")), Err(StoreError::NotFound(_))));
    // The words of an error are in the user's language, and name the file.
    let said = s.vault.read_text(&path("latin.md")).unwrap_err().to_string();
    assert_eq!(said, "latin.md: pas un fichier texte");
    let io = StoreError::Io(path("a.md"), ErrorKind::StorageFull.into()).to_string();
    assert!(io.starts_with("a.md: "), "{io}");
}

#[test]
fn a_folder_lists_what_it_holds_hidden_or_not() {
    let s =
        small("list", &[("b.md", "12"), ("A/x.md", ""), (".trash/y.md", ""), ("node_modules/z.md", ""), ("c.bin", "")]);
    let folders = Vault::with_policy(&s.root, ScanPolicy::new(Profile::Folders)).unwrap();
    let all = folders.list(&path("")).unwrap();
    let row = |name: &str| all.iter().find(|c| c.disk_name == name).unwrap();
    assert_eq!(all.len(), 5);
    assert!(row(".trash").hidden && row(".trash").folder && !row("A").hidden);
    assert_eq!((row("b.md").verdict, row("b.md").size), (Verdict::Index, 2));
    assert_eq!((row("node_modules").verdict, row("c.bin").verdict), (Verdict::Skip, Verdict::Skip));
    // Skipped or not, a file can be opened.
    assert!(
        folders.read(&path("node_modules/z.md")).is_ok() && folders.list(&path("node_modules")).unwrap().len() == 1
    );
    assert!(matches!(folders.list(&path("none")), Err(StoreError::NotFound(_))));
    assert_eq!(paths(&folders.files(&path("")).unwrap()), ["A/x.md", "b.md"]);
    assert_eq!(paths(&s.vault.files(&path("")).unwrap()), ["A/x.md", "b.md", "c.bin", "node_modules/z.md"]);
    assert_eq!(paths(&s.vault.files(&path("A")).unwrap()), ["A/x.md"]);
    assert!(s.vault.files(&path("none")).unwrap().is_empty());
}

#[test]
fn a_note_written_since_it_was_read_does_not_stay_in_the_trash() {
    let s = small("trash-read", &[("a.md", "written since"), ("b.md", "as read")]);
    let done = s.vault.trash_as_read(&path("a.md"), b"as read");
    assert!(matches!(done, Err(StoreError::ChangedOnDisk(p)) if p == path("a.md")));
    assert_eq!(s.vault.read(&path("a.md")).unwrap(), b"written since");
    assert_eq!(s.vault.trash_as_read(&path("b.md"), b"as read").unwrap(), path(".trash/b.md"));
    assert!(!s.vault.exists(&path(".trash/a.md")) && !s.vault.exists(&path("b.md")));
}

#[test]
fn the_trash_keeps_everything() {
    let s = small("trash", &[("a.md", "one"), ("dir/a.md", "two"), ("dir/b.md", "b")]);
    assert_eq!(s.vault.trash(&path("a.md")).unwrap(), path(".trash/a.md"));
    assert_eq!(s.vault.trash(&path("dir/a.md")).unwrap(), path(".trash/a 2.md"));
    assert_eq!(s.vault.trash(&path("dir")).unwrap(), path(".trash/dir"));
    assert_eq!(s.vault.read(&path(".trash/a 2.md")).unwrap(), b"two");
    assert!(s.vault.exists(&path(".trash/dir/b.md")) && !s.vault.exists(&path("dir")));
    assert!(matches!(s.vault.trash(&path("a.md")), Err(StoreError::NotFound(_))));
}
