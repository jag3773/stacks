//! A note nobody edited keeps every byte, whatever its encoding quirks (design, section 9).

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{bytes, fixture, made_here, path};
use store::{Expect, StoreError, Vault, VaultPath};

#[test]
fn roundtrip_changes_no_byte() {
    let root = fixture("roundtrip");
    let vault = Vault::open(&root).unwrap();
    let before = bytes(&root);
    let notes: Vec<VaultPath> =
        vault.files(&VaultPath::root()).unwrap().into_iter().filter(VaultPath::is_note).collect();
    assert!(notes.len() >= 40, "{}", notes.len());
    for note in &notes {
        let (text, stamp) = vault.read_text_stamped(note).unwrap_or_else(|e| panic!("{note}: {e}"));
        // Both ways to save: whatever is there, then only what was read.
        vault.write(note, text.as_bytes()).unwrap();
        assert!(matches!(
            vault.write_expecting(note, text.as_bytes(), Expect::Unchanged(stamp)),
            Err(StoreError::ChangedOnDisk(_))
        ));
        let (text, stamp) = vault.read_text_stamped(note).unwrap();
        let after = vault.write_expecting(note, text.as_bytes(), Expect::Unchanged(stamp)).unwrap();
        assert_eq!(vault.stamp(note).unwrap(), after, "the stamp returned is that of the file written");
    }
    // Same names, spelled the same, same bytes, and no file more.
    let now = bytes(&root);
    assert_eq!(now.len(), before.len());
    for (was, is) in before.iter().zip(&now) {
        assert!(was == is, "{:?}", was.0);
    }
}

/// The fixtures hold what they are there for: git or an editor may have cleaned them.
#[test]
fn the_fixtures_are_as_odd_as_they_should_be() {
    let root = fixture("odd");
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    assert!(read("CRLF.md").contains("\r\n") && !read("CRLF.md").ends_with('\n'));
    assert!(read("BOM.md").starts_with('\u{feff}'));
    assert!(read("Pier.md").contains("spring.   \n") && read("Pier.md").contains("tab\tinside"));
    assert!(!read("No Final Newline.md").ends_with('\n'));
    assert_eq!(read("Empty.md"), "");
    assert!(read("Odd Front Matter.md").contains("# a comment between keys"));
    assert!(fs::metadata(root.join("Big.md")).unwrap().len() > 2_000_000);
    assert_eq!(made_here().len(), 6);
    // The decomposed name is found by its path, which is composed.
    let vault = Vault::open(&root).unwrap();
    assert!(vault.read_text(&path("R\u{e9}sum\u{e9} NFD.md")).unwrap().starts_with("# Decomposed"));
}
