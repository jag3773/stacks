//! Sources found while writing, and the citations written into notes.

mod common;
mod notes;

use common::path;
use library::{
    cite::{
        CiteChoice, CiteRef, append_to_pandoc, cite_ref, format_cite, pandoc_citation_at, pandoc_key, pandoc_keys_in,
        pandoc_locator, search_refs, wikilink_targets_in,
    },
    properties::PropertyNames,
    settings::CiteFormat,
};
use notes::properties;
use serde_json::{Value, json};

fn source(key: &str, title: &str, authors: &str, year: &str) -> CiteRef {
    CiteRef {
        key: key.into(),
        title: title.into(),
        authors: authors.into(),
        creators: String::new(),
        year: year.into(),
        path: path(&format!("References/{key}.md")),
    }
}

fn refs() -> Vec<CiteRef> {
    vec![
        source("porterCreatingSharedValue2011", "Creating Shared Value", "Porter, Kramer", "2011"),
        source("garciamarquezOneHundredYears1967", "One Hundred Years of Solitude", "García Márquez", "1967"),
        source("kramerValue2020", "Value", "Kramer", "2020"),
    ]
}

fn keys(refs: &[CiteRef], query: &str) -> Vec<String> {
    search_refs(refs, query, 100).iter().map(|r| r.key.clone()).collect()
}

fn note(json: Value) -> Option<CiteRef> {
    cite_ref(&properties(json), &PropertyNames::default(), &path("References/note.md"))
}

fn choice(key: &str, link: Option<&str>, locator: Option<&str>) -> CiteChoice {
    CiteChoice { key: key.into(), link: link.map(Into::into), locator: locator.map(Into::into) }
}

#[test]
fn sources_are_found_by_citekey_title_author_and_year_whatever_the_accents() {
    let refs = refs();
    assert_eq!(keys(&refs, "porter"), ["porterCreatingSharedValue2011"]);
    assert_eq!(keys(&refs, "solitude"), ["garciamarquezOneHundredYears1967"]);
    assert_eq!(keys(&refs, "garcia"), ["garciamarquezOneHundredYears1967"]);
    assert_eq!(keys(&refs, "1967"), ["garciamarquezOneHundredYears1967"]);
    assert_eq!(keys(&refs, "kramer 2011"), ["porterCreatingSharedValue2011"]);
    assert!(keys(&refs, "nothing here").is_empty());
}

#[test]
fn the_start_of_a_citekey_outranks_an_author() {
    assert_eq!(keys(&refs(), "kramer"), ["kramerValue2020", "porterCreatingSharedValue2011"]);
}

#[test]
fn without_a_query_every_source_is_listed_the_newest_first() {
    let all = ["kramerValue2020", "porterCreatingSharedValue2011", "garciamarquezOneHundredYears1967"];
    assert_eq!(keys(&refs(), ""), all);
    assert_eq!(search_refs(&refs(), "", 2).len(), 2);
}

#[test]
fn what_the_picker_shows_of_a_note_comes_from_its_properties() {
    let found = note(json!({
        "citekey": "limaMethod2020", "title": "On Method", "authors": ["[[Ana Lima]]", "[[World Health Organization]]"],
        "published": "2020-05-01",
    }));
    let expected = CiteRef {
        key: "limaMethod2020".into(),
        title: "On Method".into(),
        authors: "Lima, World Health Organization".into(),
        creators: "Ana Lima, World Health Organization".into(),
        year: "2020".into(),
        path: path("References/note.md"),
    };
    assert_eq!(found, Some(expected));
    assert_eq!(note(json!({"title": "No key"})), None);
    let edited = note(json!({"citekey": "k", "editors": ["Jane Doe"], "year": 2001})).unwrap();
    assert_eq!(edited.authors, "Doe", "editors stand in for authors");
}

#[test]
fn a_source_is_found_by_the_given_name_or_the_full_name_of_an_author() {
    let source =
        note(json!({"citekey": "doeUndated", "title": "Undated Book", "authors": ["Jane Doe", "Rui Costa"]})).unwrap();
    assert_eq!(source.authors, "Doe, Costa", "the picker still shows family names");
    let refs = [source];
    for query in ["Jane", "Jane Doe", "rui costa"] {
        assert_eq!(keys(&refs, query), ["doeUndated"], "{query}");
    }
    assert!(keys(&refs, "Jane Smith").is_empty());
}

#[test]
fn a_citation_is_written_in_each_format_with_its_pages() {
    let a = choice("a2020", None, Some("12"));
    let b = choice("b2021", Some("References/b2021"), None);
    let both = [a.clone(), b.clone()];
    assert_eq!(format_cite(std::slice::from_ref(&a), CiteFormat::Pandoc), "[@a2020, p. 12]");
    assert_eq!(format_cite(&both, CiteFormat::Pandoc), "[@a2020, p. 12; @b2021]");
    assert_eq!(format_cite(&[a], CiteFormat::Wikilink), "[[a2020]], p. 12");
    assert_eq!(format_cite(&[b], CiteFormat::Wikilink), "[[References/b2021|b2021]]");
    assert_eq!(format_cite(&both, CiteFormat::Both), "[@a2020, p. 12; @b2021] [[a2020]] [[References/b2021|b2021]]");
    assert_eq!(format_cite(&[], CiteFormat::Pandoc), "");
}

#[test]
fn locators_and_keys_are_written_as_pandoc_reads_them() {
    assert_eq!(pandoc_locator("12"), "p. 12");
    assert_eq!(pandoc_locator("12-14"), "pp. 12-14");
    assert_eq!(pandoc_locator("chap. 3"), "chap. 3");
    assert_eq!(pandoc_locator("  "), "");
    assert_eq!(pandoc_key("doe:2020.x"), "@doe:2020.x");
    assert_eq!(pandoc_key("odd key"), "@{odd key}");
    assert_eq!(pandoc_key("trailing."), "@{trailing.}");
}

#[test]
fn the_pandoc_citation_around_the_cursor_is_found() {
    let line = "As shown [@a2020, p. 12] and [see @b].";
    assert_eq!(pandoc_citation_at(line, 12), Some((9, 23)));
    assert_eq!(pandoc_citation_at(line, 5), None);
    assert_eq!(pandoc_citation_at("a [[link]] b", 4), None);
    assert_eq!(append_to_pandoc(&[choice("c", None, Some("3"))]), "; @c, p. 3");
}

#[test]
fn the_sources_a_draft_cites_are_found_in_order_without_emails_and_code() {
    let text = "Intro [@a2020; -@b2021, p. 3] mail me@example.com, see @c2019.\n\
                `@notakey` [[d2018|D]] and @{odd key}.\n```\n@fenced\n```";
    let keys: Vec<String> = pandoc_keys_in(text).into_iter().map(|(key, _)| key).collect();
    assert_eq!(keys, ["a2020", "b2021", "c2019", "odd key"]);
    let links = wikilink_targets_in("x [[a#Heading|A]] ![[b.pdf#page=2]] `[[c]]` [[d]]");
    assert_eq!(links.into_iter().map(|(target, _)| target).collect::<Vec<_>>(), ["a", "b.pdf", "d"]);
}

#[test]
fn places_in_a_draft_are_counted_in_bytes_even_after_accented_code() {
    let text = "é `é` [[a]] @b";
    let (link, key) = (&wikilink_targets_in(text)[0], &pandoc_keys_in(text)[0]);
    assert!(text[link.1..].starts_with("[[a]]"));
    assert!(text[key.1..].starts_with("@b"));
}

#[test]
fn the_alias_of_a_link_in_a_table_is_not_part_of_its_target() {
    assert_eq!(wikilink_targets_in(r"| [[a2020\|A]] |"), [("a2020".to_string(), 2)]);
}
