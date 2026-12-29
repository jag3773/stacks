//! A book found by its title and its author: the cases of the plugin's `web.test.ts`.

mod common;

use common::*;
use library::metadata::{
    http::SourceError,
    lookup::{LookupOptions, LookupResult, lookup_book_by_title},
    openlibrary::searchable_title,
};
use serde_json::{Value, json};

fn by_title(http: &FakeHttp, title: &str, author: &str) -> LookupResult {
    let authors: Vec<String> = Some(author.to_string()).filter(|a| !a.is_empty()).into_iter().collect();
    run(lookup_book_by_title(title, &authors, http, &FixedClock::at(2026, 1, 31), &LookupOptions::default()))
}

fn open_library(isbn: &str, book: Value) -> Reply {
    Reply::json(&json!({ format!("ISBN:{isbn}"): book }).to_string())
}

fn garrison(title: &str, author: &str, isbn: &[&str]) -> Reply {
    let doc = json!({ "title": title, "author_name": [author], "first_publish_year": 2025, "isbn": isbn });
    Reply::json(&json!({ "numFound": 1, "docs": [doc] }).to_string())
}

fn library_with(search: Reply) -> FakeHttp {
    let record = json!({
        "title": "Inside Church Planting Movements", "subtitle": "What 25 Years of Assessments Reveal",
        "authors": [{ "name": "David Garrison" }], "publish_date": "2025", "publishers": [{ "name": "WIGTake Resources" }],
    });
    FakeHttp::routes(vec![("/search.json", search), ("/api/books", open_library("9781939124463", record))])
}

const ISBNS: &[&str] = &["1939124468", "9781939124463"];

fn searched(http: &FakeHttp, call: usize, key: &str) -> String {
    let url = url::Url::parse(&http.urls()[call]).unwrap();
    url.query_pairs().find(|(k, _)| k == key).unwrap().1.into_owned()
}

#[test]
fn a_book_is_found_by_its_title_and_author() {
    let http = library_with(garrison("Inside Church Planting Movements", "David Garrison", ISBNS));
    let r = by_title(&http, "Inside Church Planting Movements: What 25 Years of Asse…", "David Garrison").data.unwrap();
    assert_eq!((r.isbn.as_deref(), r.date.as_deref()), (Some("9781939124463"), Some("2025")));
    assert_eq!(r.publisher.as_deref(), Some("WIGTake Resources"));
    assert_eq!(r.title, "Inside Church Planting Movements: What 25 Years of Assessments Reveal");
    assert_eq!(searched(&http, 0, "title"), "Inside Church Planting Movements", "without the cut subtitle");
    assert_eq!(searched(&http, 0, "author"), "Garrison");
}

#[test]
fn a_sites_name_and_a_cut_word_are_dropped_from_the_title_searched_for() {
    let http = library_with(Reply::json(r#"{"docs":[]}"#));
    by_title(&http, "Project Hail Mary by Andy Weir | Goodreads", "Andy Weir");
    assert_eq!(searched(&http, 0, "title"), "Project Hail Mary");
    by_title(&http, "The Spontaneous Expansion of the Chu…", "Roland Allen");
    assert_eq!(searched(&http, 1, "title"), "The Spontaneous Expansion of the");
}

#[test]
fn a_result_by_another_author_or_with_another_title_is_not_taken() {
    let other = garrison("Inside Church Planting Movements", "Someone Else", ISBNS);
    let similar = garrison("Church Planting Movements", "David Garrison", &["9780972921009"]);
    for (search, title) in
        [(other, "Inside Church Planting Movements"), (similar, "Church Planting Movements Among the Unreached")]
    {
        let http = library_with(search);
        assert_eq!(by_title(&http, title, "David Garrison").data, None);
        assert_eq!(http.urls().len(), 1, "no record is asked for without a match");
    }
}

#[test]
fn a_cut_title_matches_a_result_that_starts_with_it() {
    let http = library_with(garrison("Inside Church Planting Movements", "David Garrison", ISBNS));
    let r = by_title(&http, "Inside Church Planting Mov…", "David Garrison").data.unwrap();
    assert_eq!(r.isbn.as_deref(), Some("9781939124463"));
}

#[test]
fn no_title_search_without_a_title_or_an_author() {
    let http = library_with(Reply::status(500));
    assert_eq!(by_title(&http, "", "David Garrison"), LookupResult::default());
    assert_eq!(by_title(&http, "Inside Church Planting Movements", ""), LookupResult::default());
    assert!(http.calls().is_empty());
    let r = by_title(&http, "Inside Church Planting Movements", "David Garrison");
    assert_eq!((r.failed[0].source, &r.failed[0].why), ("Open Library", &SourceError::Status(500)));
}

#[test]
fn only_a_word_cut_inside_is_dropped() {
    let text = |title: &str| searchable_title(title, "Doe").text;
    assert_eq!(text("The Long Ro..."), "The Long");
    assert_eq!(text("The Long Road ..."), "The Long Road");
}
