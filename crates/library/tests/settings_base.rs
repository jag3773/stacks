//! The settings follow the base that shows the library, ported from the plugin's `settings.test.ts`.
//! Reading the `.base` file itself belongs to `logic::base`: here its result is written by hand.

mod common;

use common::*;
use library::{
    field_map::BaseFields,
    properties::{PropertyKey, PropertyKey::*},
    settings::Settings,
};

fn base(folder: &str, properties: &[&str]) -> BaseFields {
    BaseFields {
        properties: properties.iter().map(|p| p.to_string()).collect(),
        display_names: Vec::new(),
        folder: Some(path(folder)).filter(|p| !p.is_root()),
    }
}

#[test]
fn choosing_a_base_sets_the_folder_and_matches_fields_to_its_and_its_notes_properties() {
    let vault = MemoryVault::with(&[
        (
            "Reading/Books/one.md",
            "---\nauthor: A\ndate: 2020\nCitation Key: a2020\nsource: https://x.example\nDOI: 10.1/x\n---\n",
        ),
        ("Reading/Books/two.md", "---\nDOI: 10.1/y\n---\n"),
        ("Elsewhere/other.md", "---\nisbn_number: \"123\"\n---\n"),
    ]);
    let mut books = base("Reading/Books", &["author", "date", "Citation Key"]);
    books.add_properties_of_notes(&vault).unwrap();
    // Those of the base, then those of its notes, the most used first; no note elsewhere counts.
    assert_eq!(books.properties, ["author", "date", "Citation Key", "DOI", "source"]);

    let mut s = Settings::default();
    s.adopt_base("Bases/Books.base", Some(&books), false);
    assert_eq!((s.library_base.as_str(), s.references_folder.as_str()), ("Bases/Books.base", "Reading/Books"));
    for (key, name) in [
        (Authors, "author"),
        (Published, "date"),
        (Citekey, "Citation Key"),
        (Doi, "DOI"),
        (Url, "source"),
        (Isbn, "isbn"),
    ] {
        assert_eq!(s.prop(key), name);
    }
}

#[test]
fn a_missing_or_broken_base_reports_an_error_and_changes_nothing() {
    let mut s = Settings::default();
    s.property_names.set(Authors, "creator");
    let before = s.clone();
    s.adopt_base("Broken.base", None, false);
    assert_eq!(s, Settings { library_base: "Broken.base".into(), ..before });
}

#[test]
fn after_adopting_a_base_the_attachments_folder_moves_with_the_references_folder() {
    let mut s = Settings::default();
    s.adopt_base("resources/Library.base", Some(&base("resources/zotero", &["authors"])), false);
    assert_eq!(s.references_folder, "resources/zotero");
    assert_eq!(s.attachments_folder, "resources/zotero/attachments");
}

#[test]
fn a_custom_attachments_folder_outside_the_references_folder_is_left_alone() {
    for elsewhere in ["Files/PDFs", "References old/x"] {
        let mut s = Settings { attachments_folder: elsewhere.into(), ..Settings::default() };
        s.adopt_base("Lib.base", Some(&base("Sources", &[])), false);
        assert_eq!((s.references_folder.as_str(), s.attachments_folder.as_str()), ("Sources", elsewhere));
    }
}

#[test]
fn a_base_that_excludes_a_folder_doesnt_make_it_the_destination() {
    let mut s = Settings::default();
    s.adopt_base("Lib.base", Some(&base("", &["author"])), false);
    assert_eq!(s.references_folder, "References");
    assert_eq!(s.attachments_folder, "References/attachments");
}

#[test]
fn a_folder_with_an_apostrophe_is_adopted_end_to_end() {
    let mut s = Settings::default();
    s.adopt_base("Lib.base", Some(&base("Reader's Library", &[])), false);
    assert_eq!(s.references_folder, "Reader's Library");
    assert_eq!(s.prop(Authors), "authors", "a base that names no property changes no field");
}

#[test]
fn create_base_keeps_custom_mappings_and_a_re_read_recovers_them() {
    let mut s = Settings::default();
    for (key, name) in [(Title, "name"), (Url, "source"), (Doi, "digitalId"), (Publisher, "imprint")] {
        s.property_names.set(key, name);
    }
    let before = s.property_names.clone();
    // What a base made from these fields reads back as: every property, under its field's label.
    let made = BaseFields {
        properties: before.iter().map(|(_, name)| name.to_string()).collect(),
        display_names: PropertyKey::ALL.iter().map(|k| (before.get(*k).into(), k.label().into())).collect(),
        folder: Some(path("References")),
    };
    s.adopt_base("Stacks.base", Some(&made), true);
    assert_eq!(s.property_names, before);
    s.adopt_base("Stacks.base", Some(&made), false);
    assert_eq!(s.property_names, before);
    assert_eq!(s.attachments_folder, "References/attachments");
}

#[test]
fn adopting_a_base_with_keep_mappings_changes_the_folder_but_not_the_fields() {
    let mut s = Settings::default();
    s.property_names.set(Authors, "creator");
    let other = base("Elsewhere", &["author", "date"]);
    s.adopt_base("Other.base", Some(&other), true);
    assert_eq!((s.references_folder.as_str(), s.prop(Authors)), ("Elsewhere", "creator"));
    s.adopt_base("Other.base", Some(&other), false);
    assert_eq!(s.prop(Authors), "author", "a normal adoption matches again");
}

#[test]
fn the_library_base_renamed_or_moved_is_followed_another_bases_rename_isnt() {
    let mut s = Settings { library_base: " /Library.base".into(), ..Settings::default() };
    assert!(s.follow_rename(&path("Library.base"), &path("Stacks.base")));
    assert!(s.follow_rename(&path("Stacks.base"), &path("Bases/Stacks.base")));
    assert!(!s.follow_rename(&path("Reading list.base"), &path("Reading.base")));
    assert_eq!(s.library_base, "Bases/Stacks.base");
}
