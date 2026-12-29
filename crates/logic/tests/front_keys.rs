//! Removing and renaming a property, and keys that are not a plain word.

use logic::front::{get_property, properties, remove_property, rename_property, set_property};

#[test]
fn removing_a_key_takes_its_lines_and_no_other() {
    let note = "---\r\n# top\r\na: 1\r\nk:\r\n  - x\r\n  - |\r\n    # t\r\n\r\n# after\r\nb: 2 # c\r\n---\r\nbody";
    assert_eq!(remove_property(note, "k"), "---\r\n# top\r\na: 1\r\n\r\n# after\r\nb: 2 # c\r\n---\r\nbody");
    assert_eq!(remove_property(note, "K"), note);
    assert_eq!(remove_property("no block", "k"), "no block");
}

#[test]
fn the_block_goes_with_its_last_key() {
    assert_eq!(remove_property("---\nk: 1\n---\n# T\n", "k"), "# T\n");
    assert_eq!(remove_property("\u{feff}---\nk: 1\n\n---\n# T\n", "k"), "\u{feff}# T\n");
    assert_eq!(remove_property("---\nk: 1\n---", "k"), "");
    assert_eq!(remove_property("---\n# c\nk: 1\n---\n", "k"), "---\n# c\n---\n");
    // What follows would be read as properties, or as an unclosed block.
    assert_eq!(remove_property("---\nk: 1\n---\n---\na: 1\n---\n", "k"), "---\n---\n---\na: 1\n---\n");
    assert_eq!(remove_property("---\nk: 1\n---\n---\ntext\n", "k"), "---\n---\n---\ntext\n");
}

#[test]
fn renaming_changes_the_key_alone() {
    let note = "---\na: 1\n\"k\" : # c\n  - x\n\nb: 2\n---\nk: body\n";
    assert_eq!(rename_property(note, "k", "Read on"), note.replace("\"k\"", "Read on"));
    assert_eq!(rename_property(note, "k", "a: b"), note.replace("\"k\"", "\"a: b\""));
    // Taken, missing, empty or the same: nothing to do.
    for (from, to) in [("k", "b"), ("x", "y"), ("k", ""), ("k", "k")] {
        assert_eq!(rename_property(note, from, to), note);
    }
}

#[test]
fn keys_that_need_quotes_get_them() {
    for key in [
        "a: b",
        "#x",
        "true",
        "2020",
        " x",
        "- x",
        "a\nb",
        "[[x]]",
        "\"q\"",
        "---",
        "...",
        "?",
        "é\u{301}",
        "<<",
        "~",
        "null",
    ] {
        for note in ["", "---\na: 1\n---\nbody\n", "---\r\na: 1\r\n---\r\n"] {
            let edited = set_property(note, key, &"v".into());
            assert_eq!(get_property(&edited, key), Some("v".into()), "{key:?} in {edited:?}");
            let again = set_property(&edited, key, &"w".into());
            assert_eq!(again, edited.replace(": v", ": w"));
            assert_eq!(properties(&again).len(), properties(note).len() + 1);
            assert_eq!(remove_property(&again, key), note, "{key:?}");
        }
    }
    assert_eq!(set_property("x", "", &"v".into()), "x");
    assert_eq!(set_property("---\nmy key: 1\n---\n", "my key", &"v".into()), "---\nmy key: v\n---\n");
}

#[test]
fn a_key_is_matched_as_written() {
    let note = "---\nTitle: 1\n---\n";
    assert_eq!(set_property(note, "title", &"x".into()), "---\nTitle: 1\ntitle: x\n---\n");
}
