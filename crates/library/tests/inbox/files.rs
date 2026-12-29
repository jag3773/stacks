//! Ebooks and documents, from `inbox-formats.test.ts`.

use library::{formats::FileInfo, identifiers::*, inbox::*, metadata::types::ReferenceData};

use super::*;

const ORCHARD: &[u8] = include_bytes!("../fixtures/formats/orchard.epub");
const SALT: &[u8] = include_bytes!("../fixtures/formats/salt-roads.epub");
const HARBOUR: &[u8] = include_bytes!("../fixtures/formats/harbour-lights.azw3");
const DOCX: &[u8] = include_bytes!("../fixtures/formats/water-report.docx");
const ODT: &[u8] = include_bytes!("../fixtures/formats/water-report.odt");

fn holding(file: &str, bytes: &[u8]) -> Setup {
    let s = with(&[]);
    s.vault.disk.put(file, bytes);
    s
}

fn open_library(isbn: &'static str, record: &'static str) -> impl Fn(&Request) -> Reply + Send + Sync + 'static {
    move |req| {
        let known = req.url.starts_with("https://openlibrary.org/") && req.url.contains(isbn);
        if known { Reply::json(&format!("{{\"ISBN:{isbn}\": {record}}}")) } else { Reply::status(404) }
    }
}

const ORCHARD_RECORD: &str = r#"{"title": "The Quiet Orchard", "publish_date": "2019",
    "authors": [{"name": "Miriam Okafor"}, {"name": "Tomás Reyes"}]}"#;

#[test]
fn the_inbox_takes_ebooks_kindle_files_and_documents_not_other_files() {
    let s = with(&[]);
    let takes = |p: &str| s.inbox.accepts(&path(p));
    for name in ["a.epub", "b.kepub", "c.kepub.epub", "d.mobi", "e.azw3", "f.AZW", "g.docx", "h.odt", "i.pdf", "j.md"] {
        assert!(takes(&format!("Inbox/{name}")) && takes(&format!("Inbox/sub/{name}")), "{name}");
    }
    for name in ["k.kfx", "l.doc", "m.zip", "n.txt", "o.pdf.part", ".p.pdf", "~$q.docx"] {
        assert!(!takes(&format!("Inbox/{name}")), "{name}");
    }
    assert!(!takes("Elsewhere/o.epub") && !takes("Inbox2/o.epub"), "only in the inbox folder");
}

#[test]
fn an_inbox_that_holds_the_library_is_off() {
    for folder in ["", " / ", ".", "References", "References/attachments"] {
        let s = setup_with(&[], Arc::new(FakePdf(None)), |s| s.inbox_folder = folder.to_string());
        assert!(!s.inbox.accepts(&path("References/attachments/a.pdf")), "{folder:?}");
        assert!(!s.inbox.accepts(&path("References/a.md")) && !s.inbox.accepts(&path("a.md")), "{folder:?}");
    }
    let s = setup_with(&[], Arc::new(FakePdf(None)), |s| s.inbox_folder = "/References/New/".to_string());
    assert!(s.inbox.accepts(&path("References/New/a.pdf")));
}

#[test]
fn an_epub_is_looked_up_by_its_own_isbn_and_fills_what_the_lookup_lacks() {
    let s = holding("Inbox/download (3).epub", ORCHARD);
    s.answer(open_library("9780306406157", ORCHARD_RECORD));
    let done = s.automatic("Inbox/download (3).epub");
    let (note, file) = ("References/okaforQuietOrchard2019.md", "References/attachments/okaforQuietOrchard2019.epub");
    let source = "Open Library".to_string();
    assert_eq!(done, Outcome::Created { note: path(note), file: path(file), source });
    assert!(s.urls().iter().any(|u| u.contains("9780306406157")));
    let get = |key| s.prop(note, key);
    assert_eq!((get("type"), get("title")), ("book".into(), "The Quiet Orchard".into()));
    assert_eq!((get("isbn"), get("publisher")), ("9780306406157".into(), "Fieldstone Press".into()));
    assert_eq!(get("status"), "queued");
    assert_eq!(s.list(note, "attachments"), ["[[okaforQuietOrchard2019.epub]]"]);
    assert_eq!(s.paths(), [file, note]);
}

#[test]
fn an_epub_with_its_isbn_only_on_the_copyright_page_is_looked_up_by_that() {
    let s = holding("Inbox/salt.epub", SALT);
    let record = r#"{"title": "Salt Roads", "authors": [{"name": "Idris Halloran"}], "publish_date": "2011"}"#;
    s.answer(open_library("9781566199094", record));
    let note = s.filed("Inbox/salt.epub");
    assert_eq!((s.prop(&note, "isbn"), s.prop(&note, "title")), ("9781566199094".into(), "Salt Roads".into()));
}

#[test]
fn a_kindle_book_no_lookup_knows_is_filed_from_its_own_metadata() {
    let s = holding("Inbox/B00XYZ.azw3", HARBOUR);
    let Outcome::Created { note, file, source } = s.automatic("Inbox/B00XYZ.azw3") else { panic!() };
    assert_eq!(source, "Livre Kindle");
    assert!(s.urls().iter().any(|u| u.contains("9781841953021")), "the lookup was tried");
    let get = |key| s.prop(note.as_str(), key);
    assert_eq!((get("type"), get("title")), ("book".into(), "Harbour Lights".into()));
    assert_eq!(s.list(note.as_str(), "authors"), ["[[Søren Ní Bhriain]]", "[[Ada Quist]]"]);
    assert_eq!((get("publisher"), get("published")), ("Tidewater & Sons".into(), "2015-09-30".into()));
    assert_eq!((get("year"), get("isbn")), ("2015".into(), "9781841953021".into()));
    assert_eq!(s.list(note.as_str(), "attachments"), [format!("[[{}]]", file.name())]);
    assert_eq!(file.extension(), "azw3");
}

#[test]
fn an_ebook_with_an_isbn_waits_while_offline_and_is_filed_once_online() {
    let s = holding("Inbox/harbour.mobi", HARBOUR);
    s.offline();
    for mode in [Mode::Automatic, Mode::Asked] {
        assert_eq!(s.process("Inbox/harbour.mobi", mode), Ok(Outcome::Offline));
        assert_eq!(s.paths(), ["Inbox/harbour.mobi"]);
    }
    assert!(s.vault.disk.log().is_empty(), "nothing was written");
    s.answer(|_| Reply::status(404));
    s.filed("Inbox/harbour.mobi");
    assert!(!s.has("Inbox/harbour.mobi"));
}

#[test]
fn a_word_document_is_looked_up_by_the_doi_in_its_text() {
    let s = holding("Inbox/report final v2.docx", DOCX);
    s.answer(crossref("10.1234/e2e.water", "Water Points"));
    let Outcome::Created { note, file, .. } = s.automatic("Inbox/report final v2.docx") else { panic!() };
    assert_eq!(s.prop(note.as_str(), "doi"), "10.1234/e2e.water");
    assert_eq!(file.extension(), "docx");
    assert_eq!(s.list(note.as_str(), "attachments"), [format!("[[{}]]", file.name())]);
}

#[test]
fn an_open_document_no_lookup_knows_is_filed_with_its_title_and_authors() {
    let s = holding("Inbox/report.odt", ODT);
    let note = s.filed("Inbox/report.odt");
    assert_eq!(s.prop(&note, "type"), "document");
    assert_eq!(s.prop(&note, "title"), "Water Points in the Upper Valley");
    assert_eq!(s.list(&note, "authors"), ["[[Grace Mbeki]]", "[[Lukas Brandt]]"]);
    assert_eq!(s.prop(&note, "doi"), "", "a DOI the lookup did not confirm is not written");
}

#[test]
fn an_ebook_still_being_copied_waits_and_a_command_files_it_as_it_is() {
    let s = holding("Inbox/partial.epub", &ORCHARD[..3000]);
    assert_eq!(s.automatic("Inbox/partial.epub"), Outcome::Incomplete);
    assert_eq!(s.paths(), ["Inbox/partial.epub"]);
    // It cannot be read, so it is filed under its name; an EPUB is a book all the same.
    let done = s.process("Inbox/partial.epub", Mode::Asked).unwrap();
    let note = done.note().unwrap().as_str();
    assert_eq!((s.prop(note, "title"), s.prop(note, "type")), ("partial".into(), "book".into()));
}

#[test]
fn an_ebook_of_a_reference_in_the_library_is_attached_to_it_once() {
    let note = "References/okaforQuietOrchard2019.md";
    let s = with(&[
        ("References/attachments/okaforQuietOrchard2019.pdf", "%PDF"),
        (
            note,
            "---\ncitekey: okaforQuietOrchard2019\ntype: book\ntitle: The Quiet Orchard\nisbn: \"9780306406157\"\n\
             attachments:\n  - \"[[okaforQuietOrchard2019.pdf]]\"\n---\nmy notes\n",
        ),
    ]);
    s.vault.disk.put("Inbox/orchard.epub", ORCHARD);
    let file = path("References/attachments/okaforQuietOrchard2019.epub");
    let done = s.automatic("Inbox/orchard.epub");
    assert_eq!(done, Outcome::Attached { note: path(note), file: file.clone() });
    assert_eq!(s.references(), [note]);
    let both = ["[[okaforQuietOrchard2019.epub]]", "[[okaforQuietOrchard2019.pdf]]"];
    assert_eq!(s.list(note, "attachments"), both);
    assert!(s.text(note).ends_with("---\nmy notes\n"));
    s.vault.disk.put("Inbox/orchard copy.epub", ORCHARD);
    assert_eq!(s.automatic("Inbox/orchard copy.epub"), Outcome::AlreadyFiled(file));
    assert!(s.has("Inbox/orchard copy.epub"));
}

#[test]
fn an_ebook_is_a_book_and_the_lookup_s_values_win() {
    let info = FileInfo {
        identifiers: vec![Identifier::new(IdentifierKind::Isbn, "9780306406157")],
        title: Some("T".into()),
        authors: vec!["Jane Doe".into()],
        date: Some("2001-05".into()),
        publisher: Some("P".into()),
        book: true,
        ..FileInfo::default()
    };
    let own = from_file(Some(&info), "file", "EPUB", false);
    assert_eq!((own.kind.as_str(), own.year, own.isbn.as_deref()), ("book", Some(2001), Some("9780306406157")));
    let unread = from_file(None, "scan 12", "Word document", false);
    assert_eq!((unread.title.as_str(), unread.kind.as_str()), ("scan 12", "document"));
    let found = ReferenceData {
        kind: "book".into(),
        title: "Looked up".into(),
        authors: vec!["A B".into()],
        family_names: vec!["B".into()],
        publisher: Some("Theirs".into()),
        ..ReferenceData::default()
    };
    let filled = fill_from_file(found, Some(&info));
    assert_eq!((filled.title.as_str(), &filled.authors[..]), ("Looked up", &["A B".to_string()][..]));
    assert_eq!((filled.publisher.as_deref(), filled.date.as_deref()), (Some("Theirs"), Some("2001-05")));
}

/// In place of the plugin's case without decompression: whatever the reason a file cannot be read.
#[test]
fn a_whole_ebook_that_cannot_be_read_is_filed_under_its_name() {
    let s = with(&[]);
    // A Word document: whole, and not an EPUB.
    s.vault.disk.put("Inbox/Some Book.epub", DOCX);
    let note = s.filed("Inbox/Some Book.epub");
    assert_eq!((s.prop(&note, "title"), s.prop(&note, "type")), ("Some Book".into(), "book".into()));
}

/// Filed without its DOI, the note could never be completed: nothing in the vault would hold it any more.
#[test]
fn a_file_whose_lookup_is_put_off_keeps_its_doi_and_is_completed_later() {
    for status in [429, 503] {
        let s = holding("Inbox/report.odt", ODT);
        s.answer(move |_| Reply::status(status));
        let note = s.filed("Inbox/report.odt");
        assert_eq!(s.prop(&note, "doi"), "10.1234/e2e.water", "{status}");
        assert_eq!((s.prop(&note, "year"), s.list(&note, "attachments").len()), ("".into(), 1));
        s.answer(crossref("10.1234/e2e.water", "Water Points"));
        let done = run(s.completer.complete(&path(&note), Mode::Asked)).unwrap();
        assert!(matches!(done, library::completion::Completed::Done { .. }), "{done:?}");
        assert_eq!((s.references(), s.prop(&note, "year")), (vec![note.clone()], "1843".into()));
    }
}

#[test]
fn a_pdf_whose_lookup_is_put_off_goes_to_the_reference_that_has_its_doi() {
    let known = "---\ncitekey: k\ndoi: 10.1000/xyz\n---\nmine\n";
    let s = with_pdfs(&[("References/k.md", known), ("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/xyz");
    s.answer(|_| Reply::status(500));
    assert_eq!(s.filed("Inbox/a.pdf"), "References/k.md");
    assert_eq!(s.list("References/k.md", "attachments"), ["[[k.pdf]]"]);
}
