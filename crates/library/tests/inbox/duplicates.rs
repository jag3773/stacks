//! A source in the library is never made again, whoever filed it.

use super::*;

const TWICE: &str = "---\ncitekey: lovelaceOnlinePaper1843\ndoi: 10.1000/twice\n---\n";
const NOTE: &str = "References/lovelaceOnlinePaper1843.md";

#[test]
fn a_synced_note_the_index_does_not_know_counts_as_a_duplicate() {
    let s = with(&[("Inbox/clip.md", "---\nurl: https://example.com/same\ntitle: Same\n---\n")]);
    s.vault.freeze_index();
    let other = "---\ncitekey: fromOtherDevice\nurl: https://example.com/same\n---\n";
    s.vault.disk.put("References/fromOtherDevice.md", other);
    s.answer(page("<title>Same</title>"));
    assert_eq!(s.automatic("Inbox/clip.md"), Outcome::Duplicate(path("References/fromOtherDevice.md")));
    assert!(s.has("Inbox/clip.md"));
}

#[test]
fn an_identical_pdf_is_not_filed_a_second_time() {
    let filed = "References/attachments/lovelaceOnlinePaper1843.pdf";
    let same = pdf_file("same bytes");
    let note = TWICE.replace("doi:", "pdf: \"[[lovelaceOnlinePaper1843.pdf]]\"\ndoi:");
    let s = with_pdfs(&[(NOTE, &note), (filed, &same), ("Inbox/copy.pdf", &same)], "doi:10.1000/twice");
    s.answer(crossref("10.1000/twice", "Online Paper"));
    assert_eq!(s.automatic("Inbox/copy.pdf"), Outcome::AlreadyFiled(path(filed)));
    assert!(s.has("Inbox/copy.pdf"));
    assert!(s.vault.disk.log().is_empty());
}

#[test]
fn a_different_pdf_of_the_same_reference_is_still_attached() {
    let filed = "References/attachments/lovelaceOnlinePaper1843.pdf";
    let (one, two) = (pdf_file("version one"), pdf_file("version two"));
    let s = with_pdfs(&[(NOTE, TWICE), (filed, &one), ("Inbox/v2.pdf", &two)], "doi:10.1000/twice");
    s.answer(crossref("10.1000/twice", "Online Paper"));
    let second = path("References/attachments/lovelaceOnlinePaper1843 1.pdf");
    assert_eq!(s.automatic("Inbox/v2.pdf"), Outcome::Attached { note: path(NOTE), file: second.clone() });
    assert_eq!((s.text(filed), s.text(second.as_str())), (one, two));
}

/// Two devices file one inbox. The first one's note and file arrive here before the inbox is emptied; the
/// file names no DOI to recognise its note by.
#[test]
fn a_file_another_device_filed_without_identifier_is_not_filed_again() {
    let scan = pdf_file("scan");
    let there = with(&[("Inbox/scan.pdf", &scan)]);
    let Outcome::Created { note, file, .. } = there.automatic("Inbox/scan.pdf") else { panic!() };

    let here = with(&[("Inbox/scan.pdf", &scan)]);
    here.vault.freeze_index();
    here.vault.disk.put(note.as_str(), there.text(note.as_str()));
    here.vault.disk.put(file.as_str(), &scan);
    assert_eq!(here.automatic("Inbox/scan.pdf"), Outcome::AlreadyFiled(file.clone()));
    assert_eq!(here.paths(), ["Inbox/scan.pdf", note.as_str(), file.as_str()]);

    // The same name with another content is another source.
    here.vault.disk.put("Inbox/scan.pdf", pdf_file("another"));
    let Outcome::Created { note: other, .. } = here.automatic("Inbox/scan.pdf") else { panic!() };
    assert_ne!(other, note);
}

#[test]
fn a_file_no_note_links_any_more_can_be_filed_again() {
    let scan = pdf_file("scan");
    let s = with(&[("Inbox/scan.pdf", &scan), ("References/attachments/scan.pdf", &scan)]);
    let Outcome::Created { file, .. } = s.automatic("Inbox/scan.pdf") else { panic!() };
    assert_eq!(file, path("References/attachments/Scan 1.pdf"));
}

/// The other device's note is here, its file not yet: this one is filed under the name the note links.
#[test]
fn two_devices_give_a_file_the_same_name() {
    let paper = pdf_file("paper");
    let there = with_pdfs(&[("Inbox/a.pdf", &paper)], "doi:10.1000/twice");
    there.answer(crossref("10.1000/twice", "Online Paper"));
    there.filed("Inbox/a.pdf");

    let here = with_pdfs(&[("Inbox/a.pdf", &paper), (NOTE, &there.text(NOTE))], "doi:10.1000/twice");
    here.answer(crossref("10.1000/twice", "Online Paper"));
    assert_eq!(here.filed("Inbox/a.pdf"), NOTE);
    assert_eq!(here.paths(), there.paths());
    assert_eq!(here.text(NOTE), there.text(NOTE));
}

fn clip_of_a_known_page(answer: impl Fn(&Request) -> Reply + Send + Sync + 'static) {
    let s = with(&[
        ("References/existing.md", "---\ncitekey: existing\nurl: https://example.com/item\n---\n"),
        ("Inbox/clip.md", "---\nsource: https://example.com/item\ntitle: Clip\n---\n"),
    ]);
    s.answer(answer);
    assert_eq!(s.automatic("Inbox/clip.md"), Outcome::Duplicate(path("References/existing.md")));
    assert!(s.vault.disk.log().is_empty());
}

#[test]
fn a_duplicate_clip_is_caught_whether_or_not_the_lookup_works() {
    clip_of_a_known_page(|_| Reply::status(503));
    clip_of_a_known_page(page("<title>Item</title>"));
}

#[test]
fn a_new_url_is_filed_even_when_the_lookup_fails() {
    let s = with(&[("Inbox/clip.md", "---\nurl: https://example.com/new\ntitle: New Thing\n---\n")]);
    s.answer(|_| Reply::status(503));
    assert_eq!(s.filed("Inbox/clip.md"), "References/NewThing.md");
}

#[test]
fn the_url_of_a_capture_still_matches_after_the_note_took_a_canonical_one() {
    let s = with(&[("Inbox/first.md", "---\nsource: https://example.com/original\ntitle: Clip\n---\n")]);
    s.answer(page("<meta property=\"og:url\" content=\"https://example.com/canonical\"><title>Item</title>"));
    let note = s.filed("Inbox/first.md");
    assert_eq!(s.prop(&note, "url"), "https://example.com/canonical");
    // Only the note's own properties can match now.
    s.clock.advance(60_000);
    s.vault.disk.put("Inbox/second.md", "---\nsource: https://example.com/original\ntitle: Again\n---\n");
    s.answer(|_| Reply::status(503));
    assert_eq!(s.automatic("Inbox/second.md"), Outcome::Duplicate(path(&note)));
    assert_eq!(s.references(), [note]);
}

/// The same, right after the capture, before the index has read the note.
#[test]
fn the_url_of_a_capture_matches_before_the_index_knows_the_note() {
    let s = with(&[("Inbox/first.md", "---\nsource: https://example.com/original\ntitle: Clip\n---\n")]);
    s.answer(page("<meta property=\"og:url\" content=\"https://example.com/canonical\"><title>Item</title>"));
    s.vault.freeze_index();
    let note = s.filed("Inbox/first.md");
    s.vault.disk.put("Inbox/second.md", "---\nsource: https://example.com/original\ntitle: Again\n---\n");
    assert_eq!(s.automatic("Inbox/second.md"), Outcome::Duplicate(path(&note)));
}
