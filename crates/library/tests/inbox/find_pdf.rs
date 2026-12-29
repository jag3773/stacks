//! "Find PDF": the vault cases of `fulltext.test.ts`.

use library::metadata::fulltext::{PdfCandidate, describe_candidate};
use logic::lang::in_english;

use super::*;

const NOTE: &str = "References/lovelace2020.md";
const FILED: &str = "References/attachments/lovelace2020.pdf";
const PDF: &str = "%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF";

fn note(more: &str) -> String {
    format!("---\ncitekey: lovelace2020\ndoi: 10.1038/nature12373\n{more}---\nMy notes.\n")
}

/// Unpaywall knows the work, its page does not answer, and the repository sends this.
fn open_access(download: impl Fn() -> Reply + Send + Sync + 'static) -> impl Fn(&Request) -> Reply + Send + Sync {
    move |req| match req.url.as_str() {
        url if url.starts_with("https://api.unpaywall.org/v2/") => {
            Reply::json(include_str!("../fixtures/web/unpaywall.json"))
        }
        url if url.starts_with("https://europepmc.org/") => download(),
        _ => Reply::status(404),
    }
}

fn pdf() -> Reply {
    Reply::bytes("application/pdf", PDF.as_bytes())
}

fn library(files: &[(&str, &str)], email: &str) -> Setup {
    let s = setup_with(files, Arc::new(FakePdf(None)), |s| s.crossref_mailto = email.to_string());
    s.answer(open_access(pdf));
    s
}

/// Searches, takes the first place found, and saves; the messages are in English.
fn find(s: &Setup, note: &str) -> Result<String, LibraryError> {
    in_english(|| {
        run(async {
            let offer = s.full_text.search(&path(note)).await?;
            s.full_text.save(&offer, &offer.search.candidates[0]).await.map(|p| p.to_string())
        })
    })
}

fn refusal(done: Result<String, LibraryError>) -> String {
    match done {
        Err(LibraryError::Invalid(why)) => why,
        done => panic!("{done:?}"),
    }
}

#[test]
fn the_places_are_offered_then_the_one_chosen_is_saved_and_linked() {
    let s = library(&[(NOTE, &note(""))], "me@example.org");
    let offer = run(s.full_text.search(&path(NOTE))).unwrap();
    let chosen: &PdfCandidate = &offer.search.candidates[0];
    assert!(describe_candidate(chosen).starts_with("Unpaywall"));
    assert!(!s.urls().iter().any(|u| u.starts_with("https://europepmc.org/")), "nothing is downloaded before");
    assert!(s.vault.disk.log().is_empty(), "nor written when the user cancels here");
    assert_eq!(run(s.full_text.save(&offer, chosen)), Ok(path(FILED)));
    assert_eq!(s.text(FILED), PDF);
    assert_eq!(s.list(NOTE, "attachments"), ["[[lovelace2020.pdf]]"]);
    assert!(s.text(NOTE).ends_with("---\nMy notes.\n"));
}

#[test]
fn a_file_of_the_same_name_is_never_replaced() {
    let s = library(&[(NOTE, &note("")), (FILED, "%PDF-1.4 someone else's")], "me@example.org");
    assert_eq!(find(&s, NOTE).as_deref(), Ok("References/attachments/lovelace2020 1.pdf"));
    assert_eq!(s.text(FILED), "%PDF-1.4 someone else's");
}

#[test]
fn a_note_with_a_pdf_is_refused_without_any_request_even_when_the_file_is_missing() {
    let list = "attachments: [\"[[n.epub]]\", \"[[Mine.PDF|scan]]\"]\n";
    for (more, named) in [("pdf: \"[[mine.pdf]]\"\n", "[[mine.pdf]]"), (list, "[[Mine.PDF|scan]]")] {
        let s = library(&[(NOTE, &note(more))], "me@example.org");
        let why = refusal(find(&s, NOTE));
        assert!(why.contains(&format!("already has a PDF ({named}). Remove it from attachments first")), "{why}");
        assert!(s.urls().is_empty());
    }
}

#[test]
fn a_note_with_only_an_ebook_gets_its_pdf_first() {
    let s = library(&[(NOTE, &note("attachments: [\"[[lovelace2020.epub]]\"]\n"))], "me@example.org");
    assert_eq!(find(&s, NOTE).as_deref(), Ok(FILED));
    assert_eq!(s.list(NOTE, "attachments"), ["[[lovelace2020.pdf]]", "[[lovelace2020.epub]]"]);
}

#[test]
fn a_sign_in_page_in_place_of_the_pdf_saves_nothing() {
    let s = library(&[(NOTE, &note(""))], "me@example.org");
    s.answer(open_access(|| Reply::html("<html>Sign in</html>")));
    let why = refusal(find(&s, NOTE));
    assert!(why.contains("text/html, not a PDF. Nothing was saved"), "{why}");
    assert_eq!(s.paths(), [NOTE]);
}

#[test]
fn a_missing_email_is_explained_and_the_page_is_still_tried() {
    let s = library(&[(NOTE, "---\ncitekey: n\ndoi: 10.1000/x\n---\n")], "");
    let why = refusal(find(&s, NOTE));
    assert!(why.contains("needs a contact email") && why.contains("attach your own copy"), "{why}");
    assert_eq!(s.urls(), ["https://doi.org/10.1000/x"]);
    // Without a DOI, Unpaywall cannot help either.
    s.vault.disk.put(NOTE, "---\nurl: https://a.example/post\n---\n");
    let why = refusal(find(&s, NOTE));
    assert!(why.contains("Unpaywall needs a DOI"), "{why}");
    for none in ["title: T", "url: The Economist"] {
        s.vault.disk.put(NOTE, &format!("---\n{none}\n---\n"));
        assert!(refusal(find(&s, NOTE)).contains("has no DOI or URL"), "{none}");
    }
}

#[test]
fn the_page_tried_is_the_first_address_in_a_list() {
    let s = library(&[(NOTE, "---\nurl: [The Economist, https://a.example/ports, https://b.example]\n---\n")], "");
    let why = refusal(find(&s, NOTE));
    assert!(why.contains("No PDF found"), "{why}");
    assert_eq!(s.urls(), ["https://a.example/ports"]);
}

/// The search is made, then the note becomes `after` while the PDF downloads.
fn changed_meanwhile(after: Option<&'static str>) -> (Setup, Result<String, LibraryError>) {
    let s = library(&[(NOTE, &note(""))], "me@example.org");
    let vault = s.vault.clone();
    s.answer(open_access(move || {
        match after {
            Some(text) => vault.disk.put(NOTE, text),
            None => vault.disk.remove(NOTE),
        }
        pdf()
    }));
    let done = find(&s, NOTE);
    assert!(!s.paths().iter().any(|p| p.ends_with(".pdf")));
    (s, done)
}

#[test]
fn a_download_is_not_saved_when_the_note_changed_meanwhile() {
    let own = "---\ncitekey: n\ndoi: 10.1038/nature12373\npdf: \"[[own.pdf]]\"\n---\n";
    let (s, done) = changed_meanwhile(Some(own));
    assert!(refusal(done).contains("got a PDF ([[own.pdf]]) meanwhile"));
    assert_eq!(s.text(NOTE), own);
    let (_, done) = changed_meanwhile(Some("---\ncitekey: n\ndoi: 10.1000/other\n---\n"));
    assert!(refusal(done).contains("changed while the PDF downloaded"));
    let (_, done) = changed_meanwhile(None);
    assert_eq!(done, Err(LibraryError::NotFound(path(NOTE))));
}

#[test]
fn only_a_reference_gets_a_pdf() {
    let s = library(&[("Notes/n.md", &note(""))], "me@example.org");
    assert!(refusal(find(&s, "Notes/n.md")).contains("References"));
    assert!(s.urls().is_empty());
}
