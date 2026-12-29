//! When a service fails it is named, and the others still answer.

mod common;

use std::sync::Arc;

use common::*;
use library::{
    identifiers::{
        Identifier,
        IdentifierKind::{self, *},
    },
    metadata::{
        http::SourceError,
        lookup::{LookupOptions, LookupResult, lookup},
    },
    traits::{Clock, HttpError},
};
use serde_json::{Value, json};

fn look(http: &FakeHttp, kind: IdentifierKind, value: &str) -> LookupResult {
    let clock = FixedClock::at(2026, 1, 31);
    run(lookup(&Identifier::new(kind, value), http, &clock, &LookupOptions::default()))
}

fn failures(r: &LookupResult) -> Vec<(&str, SourceError)> {
    r.failed.iter().map(|f| (f.source, f.why.clone())).collect()
}

fn google(volume: Value) -> Reply {
    Reply::json(&json!({ "items": [{ "volumeInfo": volume }] }).to_string())
}

/// Looks an ISBN up while Open Library answers this and Google Books works.
fn with_bad_open_library(bad: Reply) -> LookupResult {
    let volume = json!({ "title": "Think Again", "authors": ["Adam Grant"] });
    look(&FakeHttp::routes(vec![("openlibrary.org", bad), ("googleapis.com", google(volume))]), Isbn, "9781984878106")
}

#[track_caller]
fn assert_reported(bad: Reply, why: SourceError) {
    let r = with_bad_open_library(bad);
    assert_eq!(failures(&r), [("Open Library", why)]);
    assert_eq!(r.data.unwrap().title, "Think Again", "the other service still answers");
}

#[test]
fn lookup_survives_html_for_json() {
    assert_reported(Reply::html("<!doctype html><title>Sign in to the Wi-Fi</title>"), SourceError::Malformed);
}

#[test]
fn lookup_survives_truncated_json() {
    assert_reported(Reply::json(r#"{"ISBN:9781984878106":{"title":"Thi"#), SourceError::Malformed);
}

#[test]
fn lookup_survives_http_500() {
    assert_reported(Reply::status(500), SourceError::Status(500));
}

#[test]
fn lookup_survives_a_huge_or_deeply_nested_answer() {
    assert_reported(Reply::json(&format!("[{}1]", " ".repeat(50 << 20))), SourceError::TooLarge);
    assert_reported(Reply::json(&"[".repeat(4 << 20)), SourceError::Malformed);
    assert_reported(Reply::json(&r#"{"a":"#.repeat(1 << 20)), SourceError::Malformed);
}

#[test]
fn lookup_times_out_and_reports() {
    assert_reported(Reply::never(), SourceError::Http(HttpError::Timeout));
}

/// Every service hangs, and each wait takes its time on the clock.
#[test]
fn a_whole_lookup_ends_in_its_own_time() {
    let clock = Arc::new(FixedClock::at(2026, 1, 1));
    let (start, hands) = (clock.now_ms(), clock.clone());
    let http = FakeHttp::new(move |req| {
        hands.advance(req.timeout_ms);
        if req.url.contains("journal.example") {
            return Reply::html(
                r#"<title>P</title><meta name="citation_doi" content="10.1234/a"><meta name="citation_pmid" content="1">"#,
            );
        }
        Reply::error(HttpError::Timeout)
    });
    let options = LookupOptions { timeout_ms: 20_000, ..LookupOptions::default() };
    let id = Identifier::new(Url, "https://journal.example/a");
    let r = run(lookup(&id, &http, &*clock, &options));
    assert_eq!(clock.now_ms() - start, 20_000);
    assert_eq!(http.calls().iter().map(|c| c.timeout_ms).collect::<Vec<_>>(), [15_000, 5_000]);
    assert_eq!(r.data.as_ref().unwrap().title, "P", "what was found is kept");
    let timeout = SourceError::Http(HttpError::Timeout);
    assert_eq!(failures(&r), [("Crossref", timeout.clone()), ("doi.org", timeout.clone()), ("PubMed", timeout)]);
}

#[test]
fn a_robot_check_is_reported_and_not_taken_for_the_page() {
    for wall in [
        "<title>Just a moment...</title>",
        "<title>Robot Check</title>",
        r#"<title>Amazon</title><form action="/errors/validateCaptcha">"#,
    ] {
        let r = look(&FakeHttp::routes(vec![("shop.example", Reply::html(wall))]), Url, "https://shop.example/x");
        assert_eq!((r.data.clone(), failures(&r)), (None, vec![("page web", SourceError::Blocked)]), "{wall}");
    }
}

#[test]
fn a_portal_page_is_not_an_arxiv_answer() {
    let r = look(&FakeHttp::routes(vec![("arxiv", Reply::html("<title>Sign in</title>"))]), Arxiv, "2303.08774");
    assert_eq!(failures(&r), [("arXiv", SourceError::Malformed)]);
}

#[test]
fn failures_are_told_in_the_language_of_the_interface() {
    let told = |why: SourceError| why.to_string();
    assert_eq!(told(SourceError::Http(HttpError::Timeout)), "pas de réponse à temps");
    assert_eq!(told(SourceError::Http(HttpError::Offline("dns".into()))), "injoignable (dns)");
    assert_eq!(told(SourceError::Status(500)), "le serveur a répondu 500");
}

#[test]
fn a_page_in_latin_1_keeps_its_accents() {
    let title = |content_type: &str, body: &[u8]| {
        let http = FakeHttp::routes(vec![("site.example", Reply::bytes(content_type, body))]);
        look(&http, Url, "https://site.example/").data.unwrap().title
    };
    let latin = b"<title>L'\xe9t\xe9 \x96 f\xeate</title>";
    assert_eq!(title("text/html; charset=ISO-8859-1", latin), "L'été – fête", "from the content type");
    let mut tagged =
        b"<meta name=viewport content=x><meta http-equiv=Content-Type content='text/html; charset=windows-1252'>"
            .to_vec();
    tagged.extend_from_slice(latin);
    assert_eq!(title("text/html", &tagged), "L'été – fête", "from the page");
    assert_eq!(title("text/html", latin), "L'été – fête", "from the bytes");
    assert_eq!(title("text/html", "<title>\u{feff}été</title>".as_bytes()), "été");
    assert_eq!(title("text/html; charset=utf-8", b"<title>a\xe9</title>"), "a\u{fffd}");
}

/// The app runs lookups on other threads.
#[test]
fn a_lookup_can_move_between_threads() {
    fn is_send<T: Send>(value: T) -> T {
        value
    }
    let (http, clock) = (FakeHttp::routes(vec![]), FixedClock::at(2026, 1, 1));
    let (id, options) = (Identifier::new(Url, "https://a.example"), LookupOptions::default());
    assert_eq!(run(is_send(lookup(&id, &http, &clock, &options))).data, None);
}
