//! Files that are not all there yet, and what happens when something fails: the #30 cases of
//! `sync.test.ts`, and the #6 ones of `vault.test.ts`.

use super::*;

const CUT: &str = "%PDF-1.7\n1 0 obj";

#[test]
fn a_pdf_with_a_doi_waits_while_offline() {
    let s = with_pdfs(&[("Inbox/scan.pdf", &pdf_file("off"))], "doi:10.1000/off");
    s.offline();
    assert_eq!(s.automatic("Inbox/scan.pdf"), Outcome::Offline);
    assert_eq!(s.paths(), ["Inbox/scan.pdf"], "no note was made from the file's name");
    s.answer(crossref("10.1000/off", "Online Again"));
    assert_eq!(s.filed("Inbox/scan.pdf"), "References/lovelaceOnlineAgain1843.md");
}

#[test]
fn a_pdf_without_identifier_is_filed_offline() {
    let s = with_pdfs(&[("Inbox/notes.pdf", &pdf_file("none"))], "just some text");
    s.offline();
    s.filed("Inbox/notes.pdf");
    assert!(s.urls().is_empty());
}

#[test]
fn a_pdf_still_being_written_waits_and_is_filed_once_whole() {
    let s = with_pdfs(&[("Inbox/partial.pdf", CUT)], "doi:10.1000/partial");
    s.answer(crossref("10.1000/partial", "Partial Arrival"));
    assert_eq!(s.automatic("Inbox/partial.pdf"), Outcome::Incomplete);
    assert_eq!(s.paths(), ["Inbox/partial.pdf"]);
    assert!(s.urls().is_empty(), "not even looked up");
    s.vault.disk.put("Inbox/partial.pdf", pdf_file("whole"));
    s.filed("Inbox/partial.pdf");
    assert!(!s.has("Inbox/partial.pdf"));
}

#[test]
fn a_command_files_a_pdf_that_looks_incomplete_as_it_is() {
    let odd = "%PDF-1.4 written by a tool that leaves out %%EO";
    let s = with_pdfs(&[("Inbox/odd.pdf", odd)], "no identifier");
    assert!(s.process("Inbox/odd.pdf", Mode::Asked).unwrap().note().is_some());
    assert_eq!(s.text("References/attachments/odd.pdf"), odd);
}

/// The plugin files these too, and the rest of the download then has nowhere to go.
#[test]
fn a_command_leaves_a_file_that_is_empty_or_was_just_written() {
    let s = with(&[("Inbox/empty.pdf", ""), ("Inbox/now.pdf", CUT)]);
    let now = path("Inbox/now.pdf");
    s.vault.disk.set_modified(now.as_str(), library::traits::Clock::now_ms(&*s.clock) - 1000);
    assert_eq!(s.process("Inbox/empty.pdf", Mode::Asked), Ok(Outcome::Incomplete));
    assert_eq!(s.process("Inbox/now.pdf", Mode::Asked), Ok(Outcome::Incomplete));
    s.clock.advance(60_000);
    assert!(s.process("Inbox/now.pdf", Mode::Asked).unwrap().note().is_some());
}

#[test]
fn a_file_replaced_or_gone_during_the_lookup_is_not_filed() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("one"))], "doi:10.1000/x");
    let (vault, known) = (s.vault.clone(), crossref("10.1000/x", "X"));
    s.answer(move |req| {
        vault.disk.put("Inbox/a.pdf", CUT);
        known(req)
    });
    assert_eq!(s.automatic("Inbox/a.pdf"), Outcome::Changed);
    assert_eq!((s.paths(), s.text("Inbox/a.pdf")), (vec!["Inbox/a.pdf".to_string()], CUT.to_string()));

    s.vault.disk.put("Inbox/a.pdf", pdf_file("one"));
    let (vault, known) = (s.vault.clone(), crossref("10.1000/x", "X"));
    s.answer(move |req| {
        vault.disk.remove("Inbox/a.pdf");
        known(req)
    });
    assert_eq!(s.automatic("Inbox/a.pdf"), Outcome::NotWaiting);
    assert!(s.paths().is_empty(), "no note without its file");
    assert_eq!(s.automatic("Inbox/a.pdf"), Outcome::NotWaiting);
}

#[test]
fn a_file_filed_with_a_new_note_is_named_from_its_metadata() {
    let scan = pdf_file("scan");
    let reader = Arc::new(FakePdf(Some("doi:10.1000/xyz")));
    let s = setup_with(&[("Inbox/scan.pdf", &scan)], reader, |s| {
        s.attachment_filename_format = "{{author}}-{{year}}-{{citekey}}".to_string();
    });
    s.answer(crossref("10.1000/xyz", "Fresh Paper"));
    s.filed("Inbox/scan.pdf");
    assert!(s.has("References/attachments/Lovelace-1843-lovelaceFreshPaper1843.pdf"));
}

#[test]
fn a_second_pdf_for_a_note_just_made_is_named_from_the_metadata_too() {
    let (a, b) = (pdf_file("a"), pdf_file("b"));
    let reader = Arc::new(FakePdf(Some("doi:10.1000/xyz")));
    let s = setup_with(&[("Inbox/a.pdf", &a), ("Inbox/b.pdf", &b)], reader, |s| {
        s.attachment_filename_format = "{{author}}-{{year}}-{{title}}".to_string();
    });
    s.answer(crossref("10.1000/xyz", "Fresh Paper"));
    s.vault.freeze_index();
    let (one, two) = (path("Inbox/a.pdf"), path("Inbox/b.pdf"));
    let work = async { futures::join!(s.inbox.process(&one, Mode::Automatic), s.inbox.process(&two, Mode::Automatic)) };
    let (one, two) = run(work);
    assert_eq!(one.unwrap().note(), two.unwrap().note());
    assert_eq!(s.references().len(), 1);
    assert!(s.has("References/attachments/Lovelace-1843-Fresh Paper.pdf"));
    assert!(s.has("References/attachments/Lovelace-1843-Fresh Paper 1.pdf"));
}

#[test]
fn one_file_processed_twice_at_once_is_filed_once() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/xyz");
    s.answer(crossref("10.1000/xyz", "Fresh Paper"));
    let file = path("Inbox/a.pdf");
    let work = async { futures::join!(s.inbox.process(&file, Mode::Automatic), s.inbox.process(&file, Mode::Asked)) };
    let (one, two) = run(work);
    assert!(one.unwrap().note().is_some());
    assert_eq!(two.unwrap(), Outcome::NotWaiting);
    assert_eq!(s.paths().len(), 2);
}

#[test]
fn a_file_that_cannot_be_moved_or_linked_leaves_no_note() {
    let pdf = pdf_file("a");
    let busy = LibraryError::Io("busy".into());
    let failures = [(Op::Rename, "Inbox/a.pdf"), (Op::Write, "References/lovelaceFreshPaper1843.md")];
    for (op, at) in failures {
        let s = with_pdfs(&[("Inbox/a.pdf", &pdf)], "doi:10.1000/xyz");
        s.answer(crossref("10.1000/xyz", "Fresh Paper"));
        s.vault.disk.fail_once(op, at, busy.clone());
        assert_eq!(s.process("Inbox/a.pdf", Mode::Automatic), Err(busy.clone()), "{op:?}");
        assert_eq!(s.paths(), ["Inbox/a.pdf"], "{op:?}");
        assert_eq!(s.filed("Inbox/a.pdf"), "References/lovelaceFreshPaper1843.md", "the key was given back");
    }
}

#[test]
fn a_file_that_stays_filed_without_its_link_is_told_with_its_note() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/xyz");
    s.answer(crossref("10.1000/xyz", "Fresh Paper"));
    let filed = "References/attachments/lovelaceFreshPaper1843.pdf";
    let note = "References/lovelaceFreshPaper1843.md";
    s.vault.disk.fail(Op::Write, note, LibraryError::Io("busy".into()));
    s.vault.disk.fail(Op::Rename, filed, LibraryError::Io("busy".into()));
    let Err(LibraryError::Io(why)) = s.process("Inbox/a.pdf", Mode::Automatic) else { panic!() };
    assert!(why.contains(filed) && why.contains(note) && why.contains("busy"), "{why}");
    assert_eq!(s.paths(), [filed, note]);
}

#[test]
fn a_stopped_library_files_nothing() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/xyz");
    let (library, known) = (s.library.clone(), crossref("10.1000/xyz", "Fresh Paper"));
    s.answer(move |req| {
        library.cancel();
        known(req)
    });
    assert_eq!(s.process("Inbox/a.pdf", Mode::Automatic), Err(LibraryError::Cancelled));
    assert_eq!(s.paths(), ["Inbox/a.pdf"]);
}

#[test]
fn a_library_stopped_while_a_file_settled_asks_nothing() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/xyz");
    s.library.cancel();
    assert_eq!(s.process("Inbox/a.pdf", Mode::Automatic), Err(LibraryError::Cancelled));
    assert!(s.urls().is_empty());
}
