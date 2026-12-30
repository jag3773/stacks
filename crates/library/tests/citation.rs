//! A note's properties as a citation record, and what the record lacks.

mod notes;

use library::{
    citation::{CslItem, csl_date, field_label, missing_fields, note_to_csl},
    properties::{PropertyKey, PropertyNames},
};
use logic::lang::in_english;
use notes::{Properties, item, properties};
use serde_json::{Value, json};

fn record(json: Value) -> CslItem {
    item(json)
}

fn as_json(item: &CslItem) -> Value {
    serde_json::to_value(item).unwrap()
}

#[test]
fn a_journal_article_keeps_its_container_volume_issue_pages_issn_doi_and_full_date() {
    let item = record(json!({
        "citekey": "porter2011", "type": "article", "title": "Creating Shared Value",
        "authors": ["[[Michael E. Porter]]", "[[Mark R. Kramer]]"], "year": 2011, "published": "2011-01-15",
        "journal": "Harvard Business Review", "volume": "89", "issue": "1/2", "pages": "62-77",
        "issn": "0017-8012", "doi": "10.1000/hbr", "language": "en",
    }));
    assert_eq!(
        as_json(&item),
        json!({
            "id": "porter2011", "type": "article-journal", "title": "Creating Shared Value",
            "author": [{"family": "Porter", "given": "Michael E."}, {"family": "Kramer", "given": "Mark R."}],
            "issued": {"date-parts": [[2011, 1, 15]]}, "container-title": "Harvard Business Review",
            "volume": "89", "issue": "1/2", "page": "62-77", "ISSN": "0017-8012", "DOI": "10.1000/hbr",
            "language": "en",
        })
    );
    assert!(missing_fields(&item).is_empty());
}

#[test]
fn a_chapter_keeps_the_book_its_editors_and_the_pages_apart_from_the_authors() {
    let item = record(json!({
        "citekey": "lima2020", "type": "chapter", "title": "On Method", "authors": ["[[Ana Lima]]"],
        "editors": ["[[Gabriel García Márquez|García Márquez, Gabriel]]"], "journal": "Collected Essays",
        "publisher": "Example Press", "place": "Chicago", "pages": "1-20", "year": 2020,
    }));
    let json = as_json(&item);
    assert_eq!(json["type"], "chapter");
    assert_eq!(json["editor"], json!([{"family": "García Márquez", "given": "Gabriel"}]));
    assert_eq!(json["container-title"], "Collected Essays");
    assert_eq!(json["publisher-place"], "Chicago");
    assert!(missing_fields(&item).is_empty());
}

#[test]
fn a_book_with_editors_and_no_authors_is_complete() {
    let item = record(json!({
        "citekey": "march1999", "type": "book", "title": "Readings", "editors": ["[[Jo March]]"], "publisher": "P",
        "year": 1999,
    }));
    assert_eq!(item.author, None);
    assert!(missing_fields(&item).is_empty());
}

#[test]
fn translators_never_become_authors() {
    let item = record(json!({
        "citekey": "borges1998", "type": "book", "title": "Ficciones", "authors": ["[[Jorge Luis Borges]]"],
        "translators": ["[[Andrew Hurley]]"], "publisher": "Penguin", "edition": "2", "year": 1998,
    }));
    let json = as_json(&item);
    assert_eq!(json["author"], json!([{"family": "Borges", "given": "Jorge Luis"}]));
    assert_eq!(json["translator"], json!([{"family": "Hurley", "given": "Andrew"}]));
    assert_eq!(json["edition"], "2");
}

#[test]
fn a_book_keeps_its_publisher_place_isbn_and_date() {
    let item = record(json!({
        "citekey": "doidge2016", "type": "book", "title": "The Brain's Way of Healing",
        "authors": ["[[Norman Doidge]]"], "publisher": "Penguin Books", "place": "New York",
        "isbn": "9780143128373", "published": "2016-01-26", "year": 2016,
    }));
    let json = as_json(&item);
    assert_eq!(json["publisher"], "Penguin Books");
    assert_eq!(json["publisher-place"], "New York");
    assert_eq!(json["ISBN"], "9780143128373");
    assert_eq!(json["issued"], json!({"date-parts": [[2016, 1, 26]]}));
    assert!(missing_fields(&item).is_empty());
}

#[test]
fn the_institution_of_a_thesis_or_a_report_is_its_publisher() {
    for kind in ["thesis", "report"] {
        let item = record(json!({
            "citekey": "b2001", "type": kind, "title": "T", "authors": ["[[A B]]"], "publisher": "Univ. X",
            "published": "2001-05",
        }));
        assert_eq!(item.kind, kind);
        assert_eq!(as_json(&item)["issued"], json!({"date-parts": [[2001, 5]]}));
        assert!(missing_fields(&item).is_empty());
    }
}

#[test]
fn a_web_page_keeps_its_site_its_address_and_the_date_it_was_read() {
    let item = record(json!({
        "citekey": "how2024", "type": "webpage", "title": "How it works", "journal": "Example",
        "url": "https://example.com/how", "accessed": "2026-11-08", "language": "en",
    }));
    let json = as_json(&item);
    assert_eq!(json["container-title"], "Example");
    assert_eq!(json["URL"], "https://example.com/how");
    assert_eq!(json["accessed"], json!({"date-parts": [[2026, 11, 8]]}));
    assert!(missing_fields(&item).is_empty());
}

#[test]
fn the_address_of_a_record_is_the_first_one_its_property_holds() {
    let url = |value| record(json!({"citekey": "k", "type": "webpage", "url": value})).url;
    let (a, b) = ("https://a.example/ports", "http://b.example");
    assert_eq!(url(json!(["The Economist", a])).as_deref(), Some(a));
    assert_eq!(url(json!([a, b])).as_deref(), Some(a));
    // Without any, what is there is kept as it was.
    assert_eq!(url(json!("a.example/ports")).as_deref(), Some("a.example/ports"));
    assert_eq!(url(json!(["The Economist", "Kindle"])).as_deref(), Some("The Economist"));
    assert_eq!(url(json!([])), None);
}

#[test]
fn an_organization_stays_whole() {
    let item = record(json!({
        "citekey": "g2020", "type": "report", "title": "Global Report", "authors": ["{Elevation Worship}"], "year": 2020,
    }));
    assert_eq!(as_json(&item)["author"], json!([{"literal": "Elevation Worship"}]));
    let linked = record(json!({"citekey": "k", "translators": ["[[National Geographic|{National Geographic}]]"]}));
    assert_eq!(as_json(&linked)["translator"], json!([{"literal": "National Geographic"}]));
}

#[test]
fn a_particle_is_kept_apart_from_the_family_name() {
    let item = record(json!({"citekey": "k", "editors": ["[[Ana de la Cruz Pérez|de la Cruz Pérez, Ana]]"]}));
    let expected = json!([{"family": "Cruz Pérez", "given": "Ana", "non-dropping-particle": "de la"}]);
    assert_eq!(as_json(&item)["editor"], expected);
}

#[test]
fn custom_property_names_are_honored() {
    let mut names = PropertyNames::default();
    names.set(PropertyKey::Volume, "vol");
    names.set(PropertyKey::Journal, "publicationTitle");
    names.set(PropertyKey::Authors, "author");
    let note = properties(json!({
        "citekey": "b2000", "type": "article", "vol": "3", "publicationTitle": "J", "author": ["[[A B]]"], "volume": "9",
    }));
    let item = note_to_csl(&note, &names).unwrap();
    assert_eq!(item.volume.as_deref(), Some("3"));
    assert_eq!(item.container_title.as_deref(), Some("J"));
    assert_eq!(as_json(&item)["author"], json!([{"family": "B", "given": "A"}]));
}

#[test]
fn records_that_lack_what_their_type_needs_are_reported() {
    let none: Properties = properties(json!({"title": "No key"}));
    assert_eq!(note_to_csl(&none, &PropertyNames::default()), None);
    let book = record(json!({"citekey": "k", "type": "book", "title": "T"}));
    assert_eq!(missing_fields(&book), ["author or editor", "issued", "publisher"]);
    assert_eq!(missing_fields(&record(json!({"citekey": "k", "type": "webpage"}))), ["title", "URL"]);
    assert_eq!(field_label("issued"), "date de publication");
    assert_eq!(in_english(|| field_label("issued")), "issued");
}

#[test]
fn a_link_counts_as_the_note_it_points_to() {
    let item = record(json!({"citekey": "k", "type": "article", "journal": "[[Nature|the journal]]", "year": 2001}));
    assert_eq!(item.container_title.as_deref(), Some("Nature"));
    assert_eq!(item.kind, "article-magazine", "nothing says it is a journal's");
}

#[test]
fn a_date_that_is_not_one_is_left_out() {
    assert_eq!(csl_date("soon"), None);
    assert_eq!(csl_date("2020-02").unwrap().parts(), [2020, 2]);
    assert_eq!(record(json!({"citekey": "k", "published": "in press", "year": 2001})).issued, None);
}
