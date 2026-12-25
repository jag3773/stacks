//! What the app lists comes from the index, and is what a read of every file gives.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::{collections::BTreeSet, fs, io::ErrorKind, path::PathBuf};

use common::{path, setup, small, write};
use logic::note::Note;
use store::vault::rescan_full;

/// What the lists use of a note, but for what the index reads better.
fn known(note: &Note) -> (PathBuf, String, Vec<String>, bool) {
    (note.path.clone(), note.name.clone(), note.tags.to_vec(), note.blank)
}

/// A link with its folders counts for the note it reaches: the old reading keeps the folders.
fn links(note: &Note) -> BTreeSet<String> {
    note.links.iter().map(|key| key.as_str().rsplit('/').next().unwrap_or_default().to_string()).collect()
}

#[test]
fn the_index_lists_what_reading_every_file_gives() {
    let s = setup("listing");
    // The old reading of every file misses front matter after a byte-order mark; the index does not.
    // It also takes the links of an indented code block, and cuts at an escaped bar or a quoted comma.
    for odd in ["BOM.md", "Code.md", "Harbour Map.md"] {
        fs::remove_file(s.root.join(odd)).unwrap();
    }
    let listing = s.index().listing();
    let (notes, folders, files, _) = rescan_full(&s.root, &[]);
    let sorted = |mut paths: Vec<PathBuf>| {
        paths.sort();
        paths
    };
    let by_path = |notes: &[Note]| {
        let mut all: Vec<_> = notes.iter().map(known).collect();
        all.sort();
        all
    };
    let (ours, theirs) = (by_path(&listing.notes), by_path(&notes));
    assert_eq!(ours.len(), theirs.len());
    for (ours, theirs) in ours.iter().zip(&theirs) {
        assert_eq!(ours, theirs);
    }
    for note in &notes {
        let listed = listing.notes.iter().find(|n| n.path == note.path).unwrap();
        assert!(note.aliases.iter().all(|alias| listed.aliases.contains(alias)), "{:?}", note.path);
        // It takes the links of the properties too.
        assert!(links(note).is_subset(&links(listed)), "{:?}", note.path);
    }
    assert_eq!(sorted(listing.folders), sorted(folders));
    assert_eq!(sorted(listing.files), sorted(files));
    assert!(listing.notes.iter().all(|note| note.body.is_none()));
    assert!(listing.notes.is_sorted_by(|a, b| a.mtime >= b.mtime));
}

#[test]
fn a_note_that_is_not_text_is_listed_with_its_reason_and_is_not_empty() {
    let s = small("listing-odd", &[("Good.md", "x"), ("Blank.md", " \n")]);
    fs::write(s.root.join("Latin.md"), b"caf\xe9\n").unwrap();
    let index = s.index();
    let listing = index.listing();
    assert_eq!(listing.unread, [(s.root.join("Latin.md"), ErrorKind::InvalidData)]);
    let blank: Vec<_> = listing.notes.iter().filter(|note| note.blank).map(|note| note.name.as_str()).collect();
    assert_eq!(blank, ["Blank"]);
    let (note, why) = index.listed_note(&path("Latin.md")).unwrap();
    assert_eq!((note.name.as_str(), note.blank, why), ("Latin", false, Some(ErrorKind::InvalidData)));
    assert!(index.listed_note(&path("absent.md")).is_none());
}

#[test]
fn links_follow_a_renamed_heading_of_this_very_note() {
    let s = small(
        "headings",
        &[
            ("Map.md", "# Map\n## New name\n"),
            ("other/Map.md", "# Map\n## Old name\n"),
            ("a.md", "[[Map#Old name]] ![[map#old name|x]] [[Map#Other]] `[[Map#Old name]]`\r\n"),
            ("b.md", "[[other/Map#Old name]]\n"),
        ],
    );
    let mut index = s.index();
    let done = index.follow_heading(&path("Map.md"), "Old name", "New name").unwrap();
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(done.rewritten, [path("a.md")]);
    let text = |name: &str| fs::read_to_string(s.root.join(name)).unwrap();
    assert_eq!(text("a.md"), "[[Map#New name]] ![[map#New name|x]] [[Map#Other]] `[[Map#Old name]]`\r\n");
    assert_eq!(text("b.md"), "[[other/Map#Old name]]\n");
    // The index followed, and a second call finds nothing.
    assert!(index.follow_heading(&path("Map.md"), "Old name", "New name").unwrap().rewritten.is_empty());
    write(&s.root, "b.md", "[[Map]]");
}
