use library::{
    identifiers::{Identifier, IdentifierKind},
    library::{Completion, Sought},
};

use super::*;

fn isbn(s: &str) -> Sought<'_> {
    Sought { isbn: Some(s), ..Sought::default() }
}

fn url(s: &str) -> Sought<'_> {
    Sought { url: Some(s), ..Sought::default() }
}

#[test]
fn isbn_10_and_13_are_the_same_reference_both_ways() {
    let ten = with(&[("References/a.md", "---\nisbn: 0-14-312837-X\n---\n")]);
    assert_eq!(ten.library.find_existing(&isbn("9780143128373"), None).unwrap(), Some(path("References/a.md")));
    let thirteen = with(&[("References/b.md", "---\nisbn: 978-0-14-312837-3\n---\n")]);
    let found = |s| thirteen.library.find_existing(&isbn(s), None).unwrap();
    assert_eq!(found("014312837X"), Some(path("References/b.md")));
    assert_eq!(found("0143128370"), None, "wrong check digit");
    assert_eq!(found("9791034304370"), None, "979 is another book");
}

/// An ISBN written without quotes is a number for YAML.
#[test]
fn an_isbn_read_as_a_number_still_matches() {
    let s = with(&[("References/a.md", "---\nisbn: 9780143128373\n---\n")]);
    assert_eq!(s.library.find_existing(&isbn("014312837X"), None).unwrap(), Some(path("References/a.md")));
}

#[test]
fn only_references_are_searched_and_one_can_be_left_out() {
    let note = "---\nurl: https://example.com/item/\n---\n";
    let s = with(&[("References/a.md", note), ("Elsewhere/b.md", note)]);
    let found = |except: Option<&_>| s.library.find_existing(&url("https://example.com/item"), except).unwrap();
    assert_eq!(found(None), Some(path("References/a.md")));
    assert_eq!(found(Some(&path("References/a.md"))), None);
    assert_eq!(s.library.find_existing(&Sought::default(), None).unwrap(), None);
}

#[test]
fn an_original_capture_url_still_matches_after_the_note_took_a_canonical_one() {
    let s = with(&[("Inbox/first.md", "---\nsource: https://example.com/original\ntitle: Clip\n---\n")]);
    let canonical = ReferenceData { url: Some("https://example.com/canonical".into()), ..book("Item") };
    let clipped = s.library.properties(&path("Inbox/first.md"));
    s.vault.freeze_index();
    let original = "https://example.com/original";
    let filed = run(async {
        let lib = s.library.exclusive().await.unwrap();
        let what = Completion {
            data: Some(&canonical),
            status: Some("shelved"),
            capture_urls: &[original],
            clipped: Some(&clipped),
        };
        let filed = lib.complete(&path("Inbox/first.md"), &what).unwrap();
        // The index has not seen the note yet.
        assert_eq!(lib.find_existing(&url(original), None).unwrap(), Some(filed.clone()));
        assert_eq!(lib.find_existing(&url("https://example.com/canonical/"), None).unwrap(), Some(filed.clone()));
        filed
    });
    assert_eq!(s.prop(filed.as_str(), "url").as_deref(), Some("https://example.com/canonical"));
    // Later, only the properties of the note can match.
    s.clock.advance(60_000);
    s.vault.thaw_index();
    assert_eq!(s.library.find_existing(&url(original), None).unwrap(), Some(filed));
}

/// Another device filed the source, and the index has not read the note that came by sync.
#[test]
fn a_note_the_index_does_not_know_is_read_from_the_disk() {
    let s = with(&[]);
    s.vault.freeze_index();
    s.vault.disk.put("References/broken.md", "---\na: [\n---\n");
    s.vault.disk.put("References/binary.md", [0xff, 0xfe]);
    s.vault.disk.put("References/synced.md", "---\ndoi: 10.1000/ABC\n---\n");
    let doi = Sought { doi: Some("doi:10.1000/abc"), ..Sought::default() };
    assert_eq!(s.library.find_existing(&doi, None).unwrap(), None);
    assert_eq!(s.library.find_existing_on_disk(&doi, None).unwrap(), Some(path("References/synced.md")));
    assert_eq!(s.library.find_existing_on_disk(&doi, Some(&path("References/synced.md"))).unwrap(), None);
}

#[test]
fn a_note_that_is_gone_no_longer_holds_its_key() {
    let s = with(&[]);
    let data = ReferenceData { doi: Some("10.1000/x".into()), ..book("T") };
    let note = run(async { s.library.exclusive().await?.create(&data, "queued") }).unwrap();
    assert_eq!(s.library.find_existing(&Sought::from(&data), None).unwrap(), Some(note.clone()));
    s.vault.disk.remove(note.as_str());
    assert_eq!(s.library.find_existing(&Sought::from(&data), None).unwrap(), None);
    assert!(!s.library.citekey_taken("lovelaceT1843", None).unwrap());
}

#[test]
fn the_identifier_of_a_note_is_its_doi_then_its_isbn_then_its_url() {
    let all = "doi: https://doi.org/10.1000/x\nisbn: 9780143128373\nurl: https://a.example/\n";
    let lines: Vec<&str> = all.lines().collect();
    let note = |from: usize| format!("---\n{}\n---\n", lines[from..].join("\n"));
    let s = with(&[
        ("a.md", &note(0)),
        ("b.md", &note(1)),
        ("c.md", &note(2)),
        ("d.md", "---\nurl: ftp://x\nisbn: 12\n---\n"),
        ("e.md", "---\nurl: [The Economist, https://b.example, https://c.example]\n---\n"),
    ]);
    let of = |p: &str| s.library.identifier_of(&path(p));
    assert_eq!(of("a.md"), Some(Identifier::new(IdentifierKind::Doi, "10.1000/x")));
    assert_eq!(of("b.md"), Some(Identifier::new(IdentifierKind::Isbn, "9780143128373")));
    assert_eq!(of("c.md"), Some(Identifier::new(IdentifierKind::Url, "https://a.example/")));
    assert_eq!(of("d.md"), None);
    assert_eq!(of("e.md"), Some(Identifier::new(IdentifierKind::Url, "https://b.example")));
}

#[test]
fn a_folder_with_a_longer_name_is_another_folder() {
    let s = with(&[("References/sub/a.md", ""), ("References2/b.md", ""), ("References/c.pdf", "")]);
    assert_eq!(s.library.reference_files().unwrap(), [path("References/sub/a.md")]);
}

#[test]
fn the_names_a_key_is_made_of_come_from_the_note() {
    let s = with(&[
        ("a.md", "---\ntitle: T\nauthors: [\"[[Ludwig van Beethoven]]\"]\neditors: [X Y]\nyear: 1810-05\n---\n"),
        ("Untitled.md", "---\neditors: Doe, Jane\n---\n"),
    ]);
    let a = s.library.key_inputs(&path("a.md"));
    assert_eq!((a.title.as_str(), a.family_names, a.year), ("T", texts(&["Beethoven"]), Some(1810)));
    let b = s.library.key_inputs(&path("Untitled.md"));
    assert_eq!((b.title.as_str(), b.family_names, b.year), ("Untitled", texts(&["Doe"]), None));
}
