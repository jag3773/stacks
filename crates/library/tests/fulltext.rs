//! Finding the PDF of a source: the cases of the plugin's `fulltext.test.ts` that need no vault. "Find
//! PDF" itself, which writes in the vault, is ported with `fulltext.rs`.

mod common;

use common::*;
use library::{
    metadata::fulltext::{
        PdfCandidate, PdfSource, describe_candidate, download_pdf, find_pdf_candidates, has_pdf_magic, not_pdf_reason,
        parse_unpaywall, pdf_url_from_page,
    },
    traits::{HttpError, Response},
};
use serde_json::json;

const UNPAYWALL: &str = include_str!("fixtures/web/unpaywall.json");
const LANDING: &str = include_str!("fixtures/web/landing-page.html");
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF";

fn answer(status: u16, content_type: Option<&str>, body: &[u8]) -> Response {
    let headers = content_type.map(|t| ("Content-Type".to_string(), t.to_string())).into_iter().collect();
    Response { status, body: body.to_vec(), content_type: None, headers }
}

#[test]
fn unpaywall_gives_pdf_places_best_first_without_repeats_or_other_links() {
    let found = parse_unpaywall(&serde_json::from_str(UNPAYWALL).unwrap());
    let urls: Vec<&str> = found.iter().map(|c| c.url.as_str()).collect();
    let harvard = "https://dash.harvard.edu/bitstream/handle/1/12285462/Nanometer-Scale%20Thermometry.pdf";
    assert_eq!(urls, ["https://europepmc.org/articles/pmc4221854?pdf=render", harvard]);
    assert_eq!(describe_candidate(&found[0]), "Unpaywall : archive ouverte, manuscrit accepté, cc-by (PubMed Central)");
    assert!(describe_candidate(&found[1]).contains("manuscrit soumis"));
    assert_eq!(parse_unpaywall(&json!({ "is_oa": false, "best_oa_location": null, "oa_locations": [] })), []);
    assert_eq!(parse_unpaywall(&json!("nonsense")), []);
}

#[test]
fn a_landing_pages_pdf_must_be_a_whole_web_address() {
    let expected = "https://journals.example.org/article/file?id=10.1371/journal.pone.0000308&type=printable";
    assert_eq!(pdf_url_from_page(LANDING).as_deref(), Some(expected));
    assert_eq!(pdf_url_from_page(r#"<meta name="citation_pdf_url" content="/doi/pdf/10.1/x">"#), None);
    assert_eq!(pdf_url_from_page("<title>none</title>"), None);
    let c = PdfCandidate {
        url: "https://arxiv.org/pdf/2303.08774".into(),
        source: PdfSource::LandingPage,
        host_type: None,
        version: None,
        license: None,
        host: None,
    };
    assert_eq!(describe_candidate(&c), "Page de l'article (arxiv.org)");
}

#[test]
fn a_download_is_a_pdf_only_by_its_type_and_its_bytes() {
    assert!(has_pdf_magic(PDF) && has_pdf_magic(b"\n\n%PDF-1.4"), "a little junk in front is allowed");
    assert!(!has_pdf_magic(b"<html>") && !has_pdf_magic(b""));
    let why = |status, content_type, body| not_pdf_reason(&answer(status, content_type, body));
    assert_eq!(why(200, Some("application/pdf"), PDF), None);
    assert_eq!(why(200, Some("application/octet-stream"), PDF), None);
    assert_eq!(why(200, None, PDF), None, "no content type, but the bytes of a PDF");
    assert_eq!(
        why(200, Some("text/html; charset=utf-8"), b"<html>sign in</html>").unwrap(),
        "le serveur a envoyé text/html, pas un PDF"
    );
    assert_eq!(why(200, Some("application/pdf"), b"<html>").unwrap(), "le fichier n'est pas un PDF");
    assert!(why(403, None, PDF).unwrap().contains("403"));
}

#[test]
fn downloads_follow_redirects_to_the_web_only_and_five_at_most() {
    let to = |location: &str| Reply::status(302).header("Location", location);
    let http = FakeHttp::routes(vec![
        ("a.example/start", to("/next")),
        ("a.example/next", Reply::bytes("application/pdf", PDF)),
    ]);
    assert_eq!(run(download_pdf(&http, "https://a.example/start")).as_deref(), Ok(PDF));
    assert_eq!(http.urls(), ["https://a.example/start", "https://a.example/next"]);
    let error = |http: &FakeHttp| run(download_pdf(http, "https://a.example/x")).unwrap_err();
    let endless = FakeHttp::routes(vec![("a.example", to("https://a.example/x"))]);
    assert_eq!((error(&endless).as_str(), endless.calls().len()), ("trop de redirections", 6));
    let file = FakeHttp::routes(vec![("a.example", to("file:///etc/passwd"))]);
    assert_eq!((error(&file).as_str(), file.calls().len()), ("une redirection hors du web", 1));
    assert_eq!(error(&FakeHttp::routes(vec![("a", to("http://["))])), "une redirection vers une adresse non valide");
    let down = FakeHttp::routes(vec![("a", Reply::error(HttpError::Other("offline".into())))]);
    assert_eq!(error(&down), "offline");
}

#[test]
fn unpaywall_is_asked_only_with_a_doi_and_an_email() {
    let known = || {
        FakeHttp::routes(vec![
            ("api.unpaywall.org/v2/", Reply::json(UNPAYWALL)),
            ("https://doi.org/", Reply::html(LANDING)),
        ])
    };
    let doi = Some("10.1038/nature12373");
    let sources = |candidates: &[PdfCandidate]| candidates.iter().map(|c| c.source).collect::<Vec<_>>();

    let http = known();
    let found = run(find_pdf_candidates(&http, doi, None, "me@example.org"));
    assert_eq!(http.urls()[0], "https://api.unpaywall.org/v2/10.1038%2Fnature12373?email=me%40example.org");
    assert_eq!(sources(&found.candidates), [PdfSource::Unpaywall, PdfSource::Unpaywall, PdfSource::LandingPage]);

    let http = known();
    let found = run(find_pdf_candidates(&http, doi, None, ""));
    assert_eq!(http.urls(), ["https://doi.org/10.1038/nature12373"]);
    assert_eq!(sources(&found.candidates), [PdfSource::LandingPage]);
    assert!(found.notes.join(" ").contains("adresse de contact"));

    let nothing =
        run(find_pdf_candidates(&FakeHttp::routes(vec![]), None, Some("https://example.com/post"), "me@example.org"));
    assert_eq!((nothing.candidates.len(), nothing.notes), (0, vec!["La page de l'article a répondu 404.".to_string()]));
}

#[test]
fn each_place_that_has_nothing_says_so() {
    let notes = |unpaywall: Reply, page: Reply| {
        let http = FakeHttp::routes(vec![("api.unpaywall.org", unpaywall), ("doi.org", page)]);
        let found = run(find_pdf_candidates(&http, Some("10.1/x"), None, "me@example.org"));
        assert_eq!(found.candidates, []);
        found.notes
    };
    let empty = || Reply::html("<title>Paper</title>");
    let no_link = "La page de l'article ne mène à aucun PDF.";
    assert_eq!(notes(Reply::status(404), empty()), ["Unpaywall ne connaît pas ce DOI.", no_link]);
    assert_eq!(notes(Reply::json("{}"), empty())[0], "Unpaywall ne connaît aucun PDF en libre accès pour ce DOI.");
    assert_eq!(
        notes(Reply::status(500), Reply::html("<title>Just a moment...</title>")),
        ["Unpaywall a répondu 500.", no_link]
    );
    assert_eq!(
        notes(Reply::html("<p>"), Reply::never()),
        [
            "Unpaywall n'a pas pu être interrogé (réponse illisible).",
            "La page de l'article n'a pas pu être lue (pas de réponse à temps)."
        ]
    );
}

/// Another program of the computer, or the router, would answer there.
#[test]
fn a_page_of_the_web_never_leads_to_the_local_network() {
    let page = |pdf: &str| Reply::html(&format!("<meta name=\"citation_pdf_url\" content=\"{pdf}\">"));
    let found = |at: &'static str, pdf: &str| {
        run(find_pdf_candidates(&FakeHttp::routes(vec![(at, page(pdf))]), None, Some(at), "")).candidates.len()
    };
    assert_eq!(found("https://example.org/a", "https://example.org/a.pdf"), 1);
    assert_eq!(found("https://example.org/a", "http://127.0.0.1:631/a.pdf"), 0);
    assert_eq!(found("https://example.org/a", "http://192.168.1.1/a.pdf"), 0);
    let places =
        r#"{"oa_locations": [{"url_for_pdf": "http://192.168.1.1/a.pdf"}, {"url_for_pdf": "http://localhost/b.pdf"}]}"#;
    assert!(parse_unpaywall(&serde_json::from_str(places).unwrap()).is_empty());
    // The user's own server is free to.
    assert_eq!(found("http://192.168.1.5/a", "http://192.168.1.5/a.pdf"), 1);
}
