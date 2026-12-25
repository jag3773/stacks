use std::{collections::BTreeSet, thread};

use library::{
    citation::note_to_csl,
    library::Added,
    manual::{ManualInput, manual_reference},
    metadata::webpage::parse_webpage,
    properties::{PropertyKey, PropertyNames},
    traits::LibraryError,
};
use logic::front::{PropertyValue, get_property, properties};
use serde_json::json;

use super::*;

#[test]
fn concurrent_captures_get_distinct_citekeys() {
    let s = setup(&[], |s| {
        s.citekey_pattern = "auth.lower + year".into();
        s.filename_format = "{{title}}".into();
    });
    let titles: Vec<String> = (0..8).map(|i| format!("Book {i}")).collect();
    let paths: Vec<_> = thread::scope(|scope| {
        let one = |title: &str| {
            let (library, data) = (s.library.clone(), book(title));
            scope.spawn(move || run(async { library.exclusive().await?.create(&data, "queued") }).unwrap())
        };
        let all: Vec<_> = titles.iter().map(|t| one(t)).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let keys: BTreeSet<String> = paths.iter().filter_map(|p| s.prop(p.as_str(), "citekey")).collect();
    let wanted = ["", "a", "b", "c", "d", "e", "f", "g"].map(|suffix| format!("lovelace1843{suffix}"));
    assert_eq!(keys, wanted.into());
}

/// The index has seen neither note yet: only the library's own memory tells the second from the first.
#[test]
fn a_key_just_written_is_taken_before_the_index_knows_it() {
    let s = setup(&[], |s| {
        s.citekey_pattern = "auth.lower + year".into();
        s.filename_format = "{{title}}".into();
    });
    s.vault.freeze_index();
    let keys = run(async {
        let lib = s.library.exclusive().await.unwrap();
        ["One", "Two"].map(|t| lib.citekey_of(&lib.create(&book(t), "queued").unwrap()))
    });
    assert_eq!(keys, ["lovelace1843", "lovelace1843a"]);
    // Later, only the index speaks.
    s.vault.thaw_index();
    s.clock.advance(60_000);
    assert!(s.library.citekey_taken("LOVELACE1843A", None).unwrap());
}

#[test]
fn captures_with_the_same_filename_get_distinct_paths() {
    let s = setup(&[], |s| s.filename_format = "{{title}}".into());
    for _ in 0..2 {
        run(async { s.library.exclusive().await?.create(&book("Example Book"), "queued") }).unwrap();
    }
    assert_eq!(s.paths(), ["References/Example Book 1.md", "References/Example Book.md"]);
}

#[test]
fn concurrent_adds_of_the_same_doi_create_one_note() {
    let s = with(&[]);
    let data = ReferenceData { doi: Some("10.1000/same".into()), ..book("Same Paper") };
    let other = ReferenceData { doi: Some("https://doi.org/10.1000/SAME".into()), ..book("Same Paper") };
    let added: Vec<Added> = thread::scope(|scope| {
        let threads = [&data, &other].map(|data| {
            let library = s.library.clone();
            scope.spawn(move || run(async { library.exclusive().await?.add(data, "queued") }).unwrap())
        });
        threads.map(|t| t.join().unwrap()).into()
    });
    assert_eq!(s.paths().len(), 1);
    assert_eq!(added[0].path(), added[1].path());
    assert_eq!(added.iter().filter(|a| matches!(a, Added::New(_))).count(), 1);
}

#[test]
fn add_picks_suffixed_citekey_when_taken() {
    let s = setup(&[("References/other.md", "---\ncitekey: Lovelace1843\n---\n")], |s| {
        s.citekey_pattern = "auth.lower + year".into();
    });
    let before = s.text("References/other.md");
    let added = run(async { s.library.exclusive().await?.add(&book("One"), "queued") }).unwrap();
    assert_eq!(added, Added::New(path("References/lovelace1843a.md")));
    assert_eq!(s.prop("References/lovelace1843a.md", "citekey").as_deref(), Some("lovelace1843a"));
    // A file name counts too, without any citekey in the note.
    s.vault.disk.put("References/LOVELACE1843B.md", "mine");
    let added = run(async { s.library.exclusive().await?.add(&book("Two"), "queued") }).unwrap();
    assert_eq!(added.path(), &path("References/lovelace1843c.md"));
    assert_eq!((s.text("References/other.md"), s.text("References/LOVELACE1843B.md")), (before, "mine".into()));
}

/// The whole note as it is on disk: the plugin reads the same file.
#[test]
fn a_new_note_holds_its_properties_then_the_template() {
    let s = with(&[]);
    let data = ReferenceData {
        abstract_text: Some("About *engines*".into()),
        date: Some("1843-09-01".into()),
        publisher: Some("Taylor".into()),
        isbn: Some("9780143128373".into()),
        ..book("Notes: on the Engine")
    };
    let note = run(async { s.library.exclusive().await?.create(&data, "queued") }).unwrap();
    assert_eq!(
        s.text(note.as_str()),
        "---\ncitekey: lovelaceNotesEngine1843\ntype: book\ntitle: \"Notes: on the Engine\"\nauthors:\n  - \"[[Ada Lovelace]]\"\nyear: 1843\npublisher: Taylor\nisbn: \"9780143128373\"\nabstract: About *engines*\nstatus: queued\nadded: 2026-01-31\npublished: 1843-09-01\n---\n# Notes: on the Engine\n\n## Abstract\nAbout \\*engines\\*\n\n## Annotations\n"
    );
}

#[test]
fn settings_that_map_the_year_and_the_date_to_one_property_keep_the_full_date() {
    let s = setup(&[], |s| {
        s.property_names.set(PropertyKey::Year, "date");
        s.property_names.set(PropertyKey::Published, "date");
    });
    let data = ReferenceData { date: Some("2021-05-04".into()), year: Some(2021), ..book("T") };
    let note = run(async { s.library.exclusive().await?.create(&data, "queued") }).unwrap();
    assert_eq!(s.prop(note.as_str(), "date").as_deref(), Some("2021-05-04"));
}

#[test]
fn a_template_brings_its_own_properties() {
    let template = "---\nstatus: reading\ntopic: x # mine\n---\nBy {{authors}}\n";
    let s = setup(&[("Templates/r.md", template)], |s| s.template_path = "/Templates/r.md".into());
    let note = run(async { s.library.exclusive().await?.create(&book("T"), "queued") }).unwrap();
    let made = s.text(note.as_str());
    assert!(made.starts_with("---\nstatus: reading\ntopic: x # mine\ncitekey: lovelaceT1843\n"), "{made}");
    assert!(made.ends_with("---\nBy Ada Lovelace\n"));
}

#[test]
fn a_template_that_cannot_be_used_creates_nothing() {
    let s = setup(&[("t.md", "---\na: [\n---\nx")], |s| s.template_path = "t.md".into());
    let made = run(async { s.library.exclusive().await?.create(&book("T"), "queued") });
    assert!(matches!(made, Err(LibraryError::Invalid(_))));
    assert_eq!(s.paths(), ["t.md"]);
}

#[test]
fn stopping_while_a_template_is_read_creates_nothing() {
    let s = setup(&[("Templates/r.md", "# {{title}}\n")], |s| s.template_path = "Templates/r.md".into());
    let library = s.library.clone();
    s.vault.after_read(move |_, _| library.cancel());
    let made = run(async { s.library.exclusive().await?.create(&book("T"), "queued") });
    assert_eq!(made, Err(LibraryError::Cancelled));
    assert_eq!(s.paths(), ["Templates/r.md"]);
    let queued = run(async { s.library.exclusive().await.map(|_| ()) });
    assert_eq!(queued, Err(LibraryError::Cancelled), "nothing starts any more");
}

#[test]
fn a_disk_that_refuses_a_new_note_leaves_nothing_behind() {
    let s = with(&[]);
    let full = LibraryError::Io("disk full".into());
    s.vault.disk.fail_once(Op::Create, "", full.clone());
    let made = run(async { s.library.exclusive().await?.create(&book("T"), "queued") });
    assert_eq!(made, Err(full));
    assert!(s.paths().is_empty());
    // The key was never used: the next try gets it.
    let note = run(async { s.library.exclusive().await?.create(&book("T"), "queued") }).unwrap();
    assert_eq!(note, path("References/lovelaceT1843.md"));
}

/// A file named like the references folder stands in the way: an error, not a search without end.
#[test]
fn a_file_in_place_of_the_folder_is_an_error() {
    let s = with(&[("References", "not a folder")]);
    let made = run(async { s.library.exclusive().await?.create(&book("T"), "queued") });
    assert!(matches!(made, Err(LibraryError::NameTaken(_))));
}

#[test]
fn a_references_folder_outside_the_vault_is_refused() {
    let s = setup(&[("a.md", "")], |s| s.references_folder = "../elsewhere".into());
    assert!(!s.library.is_reference(&path("a.md")));
    let made = run(async { s.library.exclusive().await?.create(&book("T"), "queued") });
    assert!(matches!(made, Err(LibraryError::Invalid(_))));
}

// References made by hand (#16), offline.

fn by_hand(title: &str, authors: &str, date: &str, identifier: &str) -> ReferenceData {
    let input = ManualInput {
        kind: "presentation".into(),
        title: title.into(),
        authors: authors.into(),
        date: date.into(),
        identifier: identifier.into(),
    };
    manual_reference(&input).unwrap()
}

fn add(s: &Setup, data: &ReferenceData) -> Added {
    run(async { s.library.exclusive().await?.add(data, "queued") }).unwrap()
}

#[test]
fn a_new_reference_by_hand_is_a_usable_note_with_a_stable_citekey() {
    let s = with(&[]);
    let note = add(&s, &by_hand("Sermon on the Mount Notes", "Ana Lima", "1999", ""));
    assert_eq!(note, Added::New(path("References/limaSermonMountNotes1999.md")));
    let at = note.path().as_str();
    assert_eq!(s.prop(at, "citekey").as_deref(), Some("limaSermonMountNotes1999"));
    assert_eq!(s.prop(at, "type").as_deref(), Some("presentation"));
    assert_eq!(s.list(at, "authors"), ["[[Ana Lima]]"]);
    assert_eq!(get_property(&s.text(at), "published"), Some(PropertyValue::from("1999")));
    assert_eq!(s.prop(at, "status").as_deref(), Some("queued"));
}

#[test]
fn missing_authors_or_dates_and_corporate_creators_still_get_citekeys() {
    let s = setup(&[], |s| s.authors_as_links = false);
    let anonymous = add(&s, &by_hand("Untitled Field Notes", "", "", ""));
    let church = add(&s, &by_hand("Annual Report", "{Example Church}", "2023", ""));
    assert_eq!(s.prop(anonymous.path().as_str(), "citekey").as_deref(), Some("UntitledFieldNotes"));
    assert_eq!(s.prop(church.path().as_str(), "citekey").as_deref(), Some("examplechurchAnnualReport2023"));
    // An organization's name that splits as one stays plain.
    assert_eq!(s.list(church.path().as_str(), "authors"), ["Example Church"]);
}

#[test]
fn custom_property_names_are_used_for_manual_references() {
    let s = setup(&[], |s| {
        s.property_names.set(PropertyKey::Authors, "author");
        s.property_names.set(PropertyKey::Published, "date");
    });
    let note = add(&s, &by_hand("T", "Jo March", "2001-02", ""));
    let at = note.path().as_str();
    assert_eq!(s.list(at, "author"), ["[[Jo March]]"]);
    assert_eq!(s.prop(at, "date").as_deref(), Some("2001-02"));
    assert_eq!(s.prop(at, "authors"), None);
}

#[test]
fn a_manual_reference_with_a_known_identifier_is_the_existing_note() {
    let s = with(&[("References/old.md", "---\ncitekey: old\nisbn: \"9780143128373\"\n---\n")]);
    assert_eq!(add(&s, &by_hand("Dup", "", "", "014312837X")), Added::Existing(path("References/old.md")));
    assert_eq!(s.paths().len(), 1);
}

/// A page says which part of a name is the family name, and that an author is an organization. The note keeps
/// both, so what is cited from it says the same.
#[test]
fn the_parts_of_a_name_on_a_page_survive_in_the_note_and_in_its_citation() {
    let page = r#"<script type="application/ld+json">{"@type": "Book", "name": "Cien años", "isbn": "9780060883287",
        "datePublished": "1967", "publisher": "P",
        "author": {"@type": "Person", "givenName": "Gabriel", "familyName": "García Márquez"},
        "editor": {"@type": "Person", "givenName": "Ana", "familyName": "de la Cruz Pérez"},
        "translator": {"@type": "Organization", "name": "National Geographic"}}</script>"#;
    let found = parse_webpage(page, "https://books.example/cien");
    assert_eq!(found.authors, ["Gabriel García Márquez"]);
    let s = with(&[]);
    let note = run(async { s.library.exclusive().await?.create(&found, "queued") }).unwrap();
    let text = s.text(note.as_str());
    let of = |name| get_property(&text, name).unwrap();
    assert_eq!(of("authors"), PropertyValue::List(vec!["[[Gabriel García Márquez|García Márquez, Gabriel]]".into()]));
    let organization = "[[National Geographic|{National Geographic}]]";
    assert_eq!(of("translators"), PropertyValue::List(vec![organization.into()]));
    let item = note_to_csl(&properties(&text), &PropertyNames::default()).unwrap();
    let item = serde_json::to_value(item).unwrap();
    assert_eq!(item["author"], json!([{"family": "García Márquez", "given": "Gabriel"}]));
    assert_eq!(item["editor"], json!([{"family": "Cruz Pérez", "given": "Ana", "non-dropping-particle": "de la"}]));
    assert_eq!(item["translator"], json!([{"literal": "National Geographic"}]));
}
