//! Which services a lookup asks, and how their answers complete each other. The network cases of the
//! plugin's `web.test.ts` and `scholarly.test.ts`.

mod common;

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
};
use serde_json::{Value, json};

const REPO: &str = include_str!("fixtures/web/github-repo.json");
const REPO_PAGE: &str = include_str!("fixtures/web/github-repo.html");
const REPO_URL: &str = "https://github.com/example-user/obsidian-library";
const SUMMARY: &str = include_str!("fixtures/web/pubmed-esummary.json");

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

fn open_library(isbn: &str, book: Value) -> Reply {
    Reply::json(&json!({ format!("ISBN:{isbn}"): book }).to_string())
}

#[test]
fn a_github_url_goes_through_the_api_then_the_owners_profile() {
    let http = FakeHttp::routes(vec![
        ("api.github.com/repos/example-user/obsidian-library", Reply::json(REPO)),
        ("api.github.com/users/example-user", Reply::json(include_str!("fixtures/web/github-user.json"))),
    ]);
    let r = look(&http, Url, REPO_URL).data.unwrap();
    assert_eq!(
        (r.title.as_str(), r.authors, r.date.as_deref()),
        ("obsidian-library", vec!["Ada Lovelace".to_string()], Some("2026-11-08"))
    );
    assert_eq!(http.urls().len(), 2, "the page is not needed");
    assert_eq!(http.calls()[0].timeout_ms, 15_000);
    assert_eq!(r.accessed.as_deref(), Some("2026-01-31"));
}

#[test]
fn when_the_github_api_is_rate_limited_the_page_is_used() {
    let http = FakeHttp::routes(vec![
        ("api.github.com/", Reply::new(403, "application/json", r#"{"message":"API rate limit exceeded"}"#)),
        (REPO_URL, Reply::html(REPO_PAGE)),
    ]);
    let r = look(&http, Url, REPO_URL);
    assert_eq!(failures(&r), [("GitHub", SourceError::Status(403))]);
    let r = r.data.unwrap();
    assert_eq!(
        (r.title.as_str(), r.abstract_text.as_deref()),
        ("obsidian-library", Some("A full featured library plugin for Obsidian"))
    );
}

#[test]
fn github_pages_that_are_not_a_repository_are_plain_pages() {
    for page in ["https://github.com/topics/obsidian", "https://github.com/a/b/issues/4", "https://github.com/a"] {
        let http = FakeHttp::routes(vec![("https://github.com/", Reply::html("<title>Topics</title>"))]);
        assert_eq!(look(&http, Url, page).data.unwrap().title, "Topics");
        assert_eq!(http.urls(), [page]);
    }
}

#[test]
fn a_book_page_borrows_what_it_lacks_by_isbn_and_keeps_what_it_has() {
    let page = r#"<title>T</title><script type="application/ld+json">{"@type":"Book","name":"Page Title","author":{"name":"Page Author"},"isbn":"9780593135204","description":"From the page."}</script>"#;
    let book = json!({ "title": "OL Title", "authors": [{ "name": "OL Author" }], "publish_date": "May 04, 2021", "publishers": [{ "name": "Ballantine" }] });
    let http = FakeHttp::routes(vec![
        ("books.example/b", Reply::html(page)),
        ("openlibrary.org/", open_library("9780593135204", book)),
        ("googleapis.com/", google(json!({ "title": "G", "description": "<p>From Google.</p>" }))),
    ]);
    let r = look(&http, Url, "https://books.example/b").data.unwrap();
    assert_eq!(
        (r.title.as_str(), r.authors, r.family_names),
        ("Page Title", vec!["Page Author".to_string()], vec!["Author".to_string()])
    );
    assert_eq!(
        (r.date.as_deref(), r.year, r.publisher.as_deref()),
        (Some("2021-05-04"), Some(2021), Some("Ballantine"))
    );
    assert_eq!(r.abstract_text.as_deref(), Some("From the page."));
    assert_eq!(r.url.as_deref(), Some("https://books.example/b"));
}

#[test]
fn a_translator_only_amazon_page_takes_the_author_from_the_isbns_record() {
    let page = r##"<span id="productTitle">Ficciones</span><div id="bylineInfo"><span class="author"><a class="a-link-normal" href="#">Ana Translator</a><span class="contribution">(Translator)</span></span></div>
		<div id="rpi-attribute-book_details-isbn13"><div class="rpi-attribute-value"><span>978-0593135204</span></div></div>"##;
    let book = json!({ "title": "F", "authors": [{ "name": "Jorge Luis Borges" }], "publish_date": "1962" });
    let http = FakeHttp::routes(vec![
        ("www.amazon.com/dp/x", Reply::html(page)),
        ("openlibrary.org/", open_library("9780593135204", book)),
    ]);
    let r = look(&http, Url, "https://www.amazon.com/dp/x").data.unwrap();
    assert_eq!((r.authors, r.family_names), (vec!["Jorge Luis Borges".to_string()], vec!["Borges".to_string()]));
    assert_eq!(r.translators, ["Ana Translator"]);
}

#[test]
fn a_sparse_open_library_record_is_completed_from_google_books() {
    let page =
        r#"<script type="application/ld+json">{"@type":"Book","name":"Page Title","isbn":"9780593135204"}</script>"#;
    let volume = json!({ "title": "G", "authors": ["Andy Weir"], "publishedDate": "2021-05-04", "publisher": "Ballantine", "description": "Desc." });
    let http = FakeHttp::routes(vec![
        ("books.example/b", Reply::html(page)),
        ("openlibrary.org/", open_library("9780593135204", json!({ "title": "OL title" }))),
        ("googleapis.com/", google(volume)),
    ]);
    let r = look(&http, Url, "https://books.example/b").data.unwrap();
    assert_eq!((r.title.as_str(), r.authors), ("Page Title", vec!["Andy Weir".to_string()]));
    assert_eq!((r.date.as_deref(), r.publisher.as_deref()), (Some("2021-05-04"), Some("Ballantine")));
    assert_eq!(r.abstract_text.as_deref(), Some("Desc."));
}

#[test]
fn a_pmid_is_completed_through_its_doi() {
    let work = json!({ "message": {
        "type": "journal-article",
        "title": ["Safety and Efficacy of the BNT162b2 mRNA Covid-19 Vaccine"],
        "author": [{ "given": "Fernando P.", "family": "Polack" }],
        "container-title": ["New England Journal of Medicine"],
        "issued": { "date-parts": [[2020, 12, 31]] },
        "DOI": "10.1056/NEJMoa2034577",
        "URL": "https://doi.org/10.1056/nejmoa2034577",
    }});
    let http = FakeHttp::routes(vec![
        ("eutils.ncbi.nlm.nih.gov/", Reply::json(SUMMARY)),
        ("api.crossref.org/works/", Reply::json(&work.to_string())),
    ]);
    let r = look(&http, Pmid, "33301246").data.unwrap();
    assert!(http.urls()[0].contains("esummary.fcgi?db=pubmed&retmode=json&id=33301246"));
    assert_eq!(http.urls()[1], "https://api.crossref.org/works/10.1056%2FNEJMoa2034577");
    assert_eq!(r.authors[0], "Fernando P. Polack", "Crossref's full names lead");
    assert_eq!(r.journal.as_deref(), Some("New England Journal of Medicine"));
    assert_eq!(r.pages.as_deref(), Some("2603-2615"), "PubMed fills what Crossref lacks");
    assert_eq!((r.pmid.as_deref(), r.source.as_str()), (Some("33301246"), "Crossref et PubMed"));
    assert_eq!(r.accessed, None);
}

#[test]
fn a_pubmed_url_goes_to_the_e_utilities_and_not_to_the_page() {
    let http =
        FakeHttp::routes(vec![("eutils.ncbi.nlm.nih.gov/", Reply::json(&SUMMARY.replace("\"doi\"", "\"none\"")))]);
    let r = look(&http, Url, "https://pubmed.ncbi.nlm.nih.gov/33301246/").data.unwrap();
    assert_eq!((r.source.as_str(), r.doi), ("PubMed", None));
    assert_eq!(http.urls().len(), 1);
}

#[test]
fn a_pages_citation_pmid_is_looked_up_when_it_has_no_doi() {
    let page = r#"<title>Paper</title><meta name="citation_title" content="Paper"><meta name="citation_pmid" content="33301246">"#;
    let http = FakeHttp::routes(vec![
        ("journal.example/", Reply::html(page)),
        ("eutils.ncbi.nlm.nih.gov/", Reply::json(&SUMMARY.replace("\"doi\"", "\"none\""))),
    ]);
    let r = look(&http, Url, "https://journal.example/a").data.unwrap();
    assert_eq!(r.title, "Safety and Efficacy of the BNT162b2 mRNA Covid-19 Vaccine");
    assert_eq!(r.url.as_deref(), Some("https://journal.example/a"), "the page's own address is kept");
}

#[test]
fn a_page_with_a_doi_gives_the_published_work_without_a_day_of_access() {
    let page = r#"<title>P</title><meta name="citation_doi" content="10.1234/abc">"#;
    let http = FakeHttp::routes(vec![
        ("journal.example/", Reply::html(page)),
        ("doi.org/10.1234", Reply::json(r#"{"type":"article-journal","title":"Work"}"#)),
    ]);
    let r = look(&http, Url, "https://journal.example/a");
    assert!(r.failed.is_empty(), "Crossref only does not know it");
    let r = r.data.unwrap();
    assert_eq!((r.title.as_str(), r.source.as_str(), r.accessed), ("Work", "doi.org", None));
    assert_eq!(r.url.as_deref(), Some("https://journal.example/a"));
    assert_eq!(http.calls().last().unwrap().headers[0].1, "application/vnd.citationstyles.csl+json");
}

#[test]
fn crossref_is_given_the_contact_address() {
    let http = FakeHttp::routes(vec![]);
    let options = LookupOptions { crossref_mailto: Some("me+x@example.org".into()), ..LookupOptions::default() };
    let r = run(lookup(&Identifier::new(Doi, "10.1/<a>"), &http, &FixedClock::at(2026, 1, 1), &options));
    assert_eq!((r.data, r.failed), (None, vec![]), "unknown is not a failure");
    let asked =
        ["https://api.crossref.org/works/10.1%2F%3Ca%3E?mailto=me%2Bx%40example.org", "https://doi.org/10.1%2F%3Ca%3E"];
    assert_eq!(http.urls(), asked);
}

#[test]
fn an_arxiv_number_keeps_its_slash() {
    let http = FakeHttp::routes(vec![(
        "arxiv.org",
        Reply::new(200, "application/atom+xml", "<feed><entry><title>T</title></entry></feed>"),
    )]);
    assert_eq!(look(&http, Arxiv, "hep-th/9901001").data.unwrap().source, "arXiv");
    assert_eq!(http.urls(), ["https://export.arxiv.org/api/query?id_list=hep-th/9901001"]);
}
