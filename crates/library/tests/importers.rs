//! Reading CSL-JSON and RIS files, and telling the formats apart. Ported from the plugin's
//! `importers.test.ts`; BibTeX is in `bibtex.rs`, what an import does with the records in `import_plan.rs`.

use library::{
    importers::{
        Diagnostic, Importer, Parsed, Record,
        csljson::{CslJson, csl_date_to_iso, parse_csl_json},
        detect::{Format, format_of},
        record::split_keywords,
        ris::{Ris, parse_ris, ris_date},
    },
    names::PersonName,
};
use logic::lang::in_english;
use serde_json::json;

fn told(diagnostics: &[Diagnostic]) -> Vec<String> {
    diagnostics.iter().map(|d| format!("{}: {}", d.record, d.problem)).collect()
}

fn tags(r: &Record) -> Vec<&str> {
    r.tags.iter().map(|t| t.tag.as_str()).collect()
}

fn literal(name: &str) -> PersonName {
    PersonName::literal(name)
}

#[test]
fn csl_json_gives_fields_names_dates_identifiers_and_keys() {
    let file = include_bytes!("fixtures/importers/library.csl.json");
    let Parsed { records, diagnostics, .. } = in_english(|| CslJson.parse(file)).unwrap();
    // The entry that is not an object and the second doe2020 are skipped.
    let [a, b, odd, no_id] = &records[..] else { panic!("{} records", records.len()) };
    assert_eq!(a.citekey.as_deref(), Some("doe2020"));
    assert_eq!(a.data.kind, "article");
    assert_eq!(a.data.authors, ["Jane Doe", "Ludwig van Beethoven", "World Health Organization"]);
    let beethoven = PersonName {
        family: Some("Beethoven".into()),
        given: Some("Ludwig".into()),
        particle: Some("van".into()),
        ..PersonName::default()
    };
    assert_eq!(a.data.names.authors[1], Some(beethoven));
    assert_eq!(a.data.family_names, ["Doe", "Beethoven", "World Health Organization"]);
    assert_eq!(a.data.editors, ["Rick Roe"]);
    assert_eq!(a.data.date.as_deref(), Some("2020-05-04"));
    assert_eq!(a.data.year, Some(2020));
    assert_eq!(a.data.accessed.as_deref(), Some("2024-01-02"));
    assert_eq!(a.data.journal.as_deref(), Some("Journal of Things"));
    assert_eq!(a.data.volume.as_deref(), Some("12"));
    assert_eq!(a.data.doi.as_deref(), Some("10.1000/ABC"));
    assert_eq!(tags(a), ["climate", "policy"]);
    assert_eq!(a.notes, ["Read twice."]);
    assert_eq!(a.unmapped, ["medium"]);
    assert_eq!(b.citekey, None, "the address of a Zotero item is not a citekey");
    assert_eq!(b.zotero_key.as_deref(), Some("ABCD2345"), "but it links to the item");
    assert_eq!(b.data.date.as_deref(), Some("1999-03"));
    assert_eq!(b.data.isbn.as_deref(), Some("9780143128373"));
    assert_eq!(b.data.place.as_deref(), Some("Chicago"));
    assert_eq!(odd.data.kind, "document");
    assert_eq!(no_id.citekey, None);
    assert_eq!(
        told(&diagnostics),
        [
            "record 2: id \"http://zotero.org/users/1/items/ABCD2345\" isn't a citekey; one is made from the pattern in settings",
            "odd: type \"hologram\" imported as a document",
            "odd: issued date can't be read",
            "record 4: not an object; skipped",
            "doe2020: id used by an earlier record; record 5 skipped",
            "record 6: no id; a citekey is made from the pattern in settings",
        ]
    );
}

#[test]
fn csl_json_comes_in_other_shapes() {
    let count = |text: &str| parse_csl_json(text).unwrap().records.len();
    assert_eq!(count(r#"{"id": "one", "type": "book", "title": "T"}"#), 1, "a single item");
    assert_eq!(count(r#"{"items": [{"id": "x", "type": "book", "title": "T"}]}"#), 1);
    assert_eq!(CslJson.parse(b"\xef\xbb\xbf[]").unwrap().records.len(), 0, "a byte-order mark and an empty list");
    in_english(|| {
        let refused = |text: &str| parse_csl_json(text).unwrap_err().to_string();
        assert!(refused("[{").starts_with("Not valid JSON"));
        assert!(refused("42").starts_with("Not CSL-JSON"));
        assert!(refused("{\"items\": []}").starts_with("Not CSL-JSON"));
    });
    assert!(parse_csl_json("[{").unwrap_err().to_string().starts_with("JSON non valide"), "in French elsewhere");
    assert_eq!(csl_date_to_iso(&json!({"literal": "Spring 2003"})).as_deref(), Some("2003"));
    assert_eq!(csl_date_to_iso(&json!("2021-05")).as_deref(), Some("2021-05"));
    let film = r#"[{"id": "f", "type": "motion_picture", "title": "F", "citation-key": "lee2000",
        "director": [{"family": "Lee", "given": "Ang"}]}]"#;
    let film = &parse_csl_json(film).unwrap().records[0];
    assert_eq!(film.citekey.as_deref(), Some("lee2000"), "citation-key wins over id");
    assert_eq!(film.data.authors, ["Ang Lee"], "a film's director is its author");
    assert_eq!(film.data.kind, "video");
}

#[test]
fn csl_json_reports_the_short_titles_it_does_not_import() {
    let item = r#"[{"id": "x2020", "type": "article-journal", "title": "A Long Title", "title-short": "Long",
        "container-title": "Journal of Things", "container-title-short": "J. Things"}]"#;
    assert_eq!(parse_csl_json(item).unwrap().records[0].unmapped, ["title-short", "container-title-short"]);
}

#[test]
fn a_zotero_group_address_keeps_its_library() {
    let item = r#"[{"id": "http://zotero.org/groups/123/items/ABCD2345", "type": "book", "title": "Group Book"}]"#;
    let r = &parse_csl_json(item).unwrap().records[0];
    assert_eq!((r.zotero_key.as_deref(), r.zotero_library.as_deref()), (Some("ABCD2345"), Some("groups/123")));
}

#[test]
fn ris_gives_tags_repeats_continuations_and_diagnostics() {
    let file = include_bytes!("fixtures/importers/library.ris");
    let Parsed { records, diagnostics, .. } = in_english(|| Ris.parse(file)).unwrap();
    let [doe, book, odd] = &records[..] else { panic!("{} records", records.len()) };
    assert_eq!(doe.citekey.as_deref(), Some("doe2020"));
    assert_eq!(doe.data.kind, "article");
    assert_eq!(doe.data.authors, ["Jane Doe", "Ludwig van Beethoven", "World Health Organization"]);
    assert_eq!(doe.data.title, "A Study of Many Things", "a line that goes on");
    assert_eq!(doe.data.journal.as_deref(), Some("Journal of Things"));
    assert_eq!(doe.data.date.as_deref(), Some("2020-05-04"), "the whole date of DA beats the year of PY");
    assert_eq!(doe.data.pages.as_deref(), Some("1-10"));
    assert_eq!(doe.data.issn.as_deref(), Some("1234-5678"));
    assert_eq!(doe.data.doi.as_deref(), Some("10.1000/abc"));
    assert_eq!(tags(doe), ["climate", "policy", "law"]);
    assert_eq!(doe.attachments, ["file:///Users/x/papers/doe.pdf"]);
    assert_eq!(doe.data.abstract_text.as_deref(), Some("First line.\nSecond line."));
    assert_eq!(doe.notes, ["A note."]);
    assert_eq!(doe.unmapped, ["M3"]);

    assert_eq!(book.citekey, None, "a number is not a citekey");
    assert_eq!(book.data.kind, "book");
    assert_eq!(book.data.date.as_deref(), Some("1999"));
    assert_eq!(book.data.isbn.as_deref(), Some("9780143128373"));
    assert_eq!(book.data.editors, ["Rick Roe"]);
    assert_eq!(book.data.place.as_deref(), Some("Chicago"));
    assert_eq!(odd.data.kind, "document");

    let problems = told(&diagnostics);
    for problem in [
        "line 27: the record has no ER line; it ends where the next one starts",
        "record 2 (line 27): ID \"42\" isn't a citekey; one is made from the pattern in settings",
        "record 3 (line 36): type WIDGET imported as a document",
        "record 3 (line 36): date \"sometime\" can't be read",
        "record 3 (line 36): SN \"not-a-number\" isn't an ISBN or ISSN",
        "file: 1 line outside any record ignored",
    ] {
        assert!(problems.iter().any(|p| p == problem), "{problem}\n{problems:#?}");
    }
    assert_eq!(ris_date("2021/5//").as_deref(), Some("2021-05"));
    assert_eq!(ris_date("2021-05-04").as_deref(), Some("2021-05-04"));
}

#[test]
fn ris_reads_an_organization_whole() {
    let r = &parse_ris("TY  - RPRT\nAU  - World Health Organization\nTI  - T\nER  - ").records[0];
    assert_eq!(r.data.names.authors, [Some(literal("World Health Organization"))]);
}

#[test]
fn the_format_is_told_by_the_content_then_the_extension() {
    let zotero = br#"{"config":{},"items":[{"itemType":"book","key":"ABCD2345"}]}"#;
    assert_eq!(format_of(b"[{}]", "x.json"), Some(Format::CslJson));
    assert_eq!(format_of(zotero, "x.json"), Some(Format::Zotero));
    assert_eq!(format_of("\u{feff}TY  - JOUR\nER  - \n".as_bytes(), "export.txt"), Some(Format::Ris));
    assert_eq!(format_of(b"% c\n@article{a, title={T}}", "refs.txt"), Some(Format::Bibtex));
    assert_eq!(format_of(b"", "refs.bib"), Some(Format::Bibtex));
    assert_eq!(format_of(b"hello", "notes.md"), None);
    // One importer answers for each.
    for (bytes, name) in [(&b"[{}]"[..], "CSL-JSON"), (zotero, "Zotero"), (b"TY  - JOUR", "RIS"), (b"@a{b,}", "BibTeX")]
    {
        let importer = library::importers::detect(bytes, "x.txt").unwrap();
        assert_eq!(importer.name(), name);
        assert!(importer.detects(bytes, "x.txt"));
        assert_eq!(importer.whole_library(), name == "Zotero");
    }
}

#[test]
fn a_list_of_keywords_splits_at_commas_or_semicolons() {
    assert_eq!(split_keywords("a, b , a"), ["a", "b"]);
    assert_eq!(split_keywords("one, two; three"), ["one, two", "three"]);
}
