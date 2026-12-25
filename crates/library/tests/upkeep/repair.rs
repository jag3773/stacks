use library::{
    health::AttachmentRepair,
    maintenance::{apply_repair, check, describe_repair},
    traits::LibraryError,
};

use super::*;

const NOTE: &str = "References/smith2020.md";
const PDF: &str = "References/attachments/smith2020.pdf";
const EPUB: &str = "References/attachments/smith2020.epub";

fn repairs(s: &Setup) -> Vec<AttachmentRepair> {
    check(&s.library).unwrap().repairs
}

fn apply(s: &Setup, r: &AttachmentRepair) -> Result<bool, LibraryError> {
    run(async { apply_repair(&s.library.exclusive().await?, r) })
}

fn only(s: &Setup) -> AttachmentRepair {
    let all = repairs(s);
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].clone()
}

fn repair(file: Option<&str>, previous: Option<&str>, legacy: Option<&str>) -> AttachmentRepair {
    let text = |s: &str| s.to_string();
    AttachmentRepair { note: path(NOTE), file: file.map(path), previous: previous.map(text), legacy: legacy.map(text) }
}

#[test]
fn the_older_pdf_property_moves_into_the_attachments_and_leads_to_the_pdf_named_after_the_citekey() {
    let note = "---\n# mine\ncitekey: smith2020\npdf: \"[[old.pdf]]\"\nattachments:\n  - \"[[old.pdf]]\"\n  - \"[[notes.txt]]\"\n---\nBody  \r\n";
    let s = with(&[(NOTE, note), (PDF, "")]);
    let r = only(&s);
    assert!(apply(&s, &r).unwrap());
    // Every byte that is not of the two properties stays.
    let wanted = "---\n# mine\ncitekey: smith2020\nattachments:\n  - \"[[smith2020.pdf]]\"\n  - \"[[notes.txt]]\"\n---\nBody  \r\n";
    assert_eq!(s.text(NOTE), wanted);
    // Already repaired: the note is no longer what was checked.
    assert!(!apply(&s, &r).unwrap());
    assert_eq!(s.text(NOTE), wanted);
}

#[test]
fn the_older_pdf_goes_first_so_it_stays_the_pdf_of_the_note() {
    let note = "---\ncitekey: smith2020\npdf: \"[[smith2020.pdf]]\"\nattachments: [\"[[other.pdf]]\", \"[[smith2020.pdf]]\"]\n---\n";
    let s = with(&[(NOTE, note), (PDF, ""), ("References/attachments/other.pdf", "")]);
    assert!(apply(&s, &only(&s)).unwrap());
    assert_eq!(s.prop(NOTE, "pdf"), None);
    assert_eq!(s.list(NOTE, "attachments"), ["[[smith2020.pdf]]", "[[other.pdf]]"]);
}

#[test]
fn an_older_pdf_that_is_not_in_the_attachments_is_put_first() {
    let note = "---\ncitekey: smith2020\npdf: \"[[smith2020.pdf]]\"\nattachments: [\"[[extra.zip]]\"]\n---\n";
    let s = with(&[(NOTE, note), (PDF, ""), ("References/attachments/extra.zip", "")]);
    let r = only(&s);
    assert_eq!(r, repair(None, None, Some("[[smith2020.pdf]]")));
    assert!(apply(&s, &r).unwrap());
    assert_eq!(s.prop(NOTE, "pdf"), None);
    assert_eq!(s.list(NOTE, "attachments"), ["[[smith2020.pdf]]", "[[extra.zip]]"]);
}

#[test]
fn a_broken_link_to_an_ebook_leads_to_the_ebook_named_after_the_citekey() {
    let note = "---\ncitekey: smith2020\nattachments: [\"[[Old name.epub]]\", \"[[smith2020.pdf]]\"]\n---\n";
    let s = with(&[(NOTE, note), (PDF, ""), (EPUB, "")]);
    let r = only(&s);
    assert_eq!(r, repair(Some(EPUB), Some("[[Old name.epub]]"), None));
    assert!(apply(&s, &r).unwrap());
    assert_eq!(s.list(NOTE, "attachments"), ["[[smith2020.epub]]", "[[smith2020.pdf]]"]);
}

#[test]
fn a_note_without_attachments_gets_its_file_that_nothing_links_to() {
    let s = with(&[(NOTE, "---\ncitekey: smith2020\n---\n"), (PDF, "")]);
    let r = only(&s);
    assert_eq!(r, repair(Some(PDF), None, None));
    assert!(apply(&s, &r).unwrap());
    assert_eq!((s.prop(NOTE, "pdf"), s.list(NOTE, "attachments")), (None, texts(&["[[smith2020.pdf]]"])));
}

#[test]
fn a_repair_that_came_too_late_does_not_change_the_pdf_of_the_note() {
    let s = with(&[(NOTE, "---\ncitekey: smith2020\n---\n"), (PDF, ""), ("References/attachments/scan.pdf", "")]);
    let r = only(&s);
    // The note gets a PDF while the preview is open.
    let changed = "---\ncitekey: smith2020\nattachments: [\"[[scan.pdf]]\"]\n---\n";
    s.vault.disk.put(NOTE, changed);
    assert!(!apply(&s, &r).unwrap());
    assert_eq!(s.text(NOTE), changed);
    // A file in another format is linked all the same: the PDF stays.
    s.vault.disk.put(EPUB, "");
    let ebook = repairs(&s).into_iter().find(|r| r.file == Some(path(EPUB))).unwrap();
    assert!(apply(&s, &ebook).unwrap());
    assert_eq!(s.list(NOTE, "attachments"), ["[[smith2020.epub]]", "[[scan.pdf]]"]);
}

#[test]
fn a_repair_is_skipped_when_its_note_or_file_is_gone_and_says_when_the_disk_refuses() {
    let s = with(&[(NOTE, "---\ncitekey: smith2020\n---\n"), (PDF, "")]);
    let r = only(&s);
    s.vault.disk.fail_once(Op::Write, NOTE, LibraryError::Io("disk".into()));
    assert_eq!(apply(&s, &r), Err(LibraryError::Io("disk".into())));
    s.vault.disk.remove(PDF);
    assert!(!apply(&s, &r).unwrap());
    s.vault.disk.put(PDF, "");
    s.vault.disk.remove(NOTE);
    assert!(!apply(&s, &r).unwrap());
}

#[test]
fn the_preview_of_a_repair_says_what_changes() {
    let line = |r| describe_repair(&r, "attachments", "pdf");
    let from = |s: &str| Some(s.to_string());
    let base = repair(Some(PDF), None, None);
    assert_eq!(line(base.clone()), format!("(rien)  →  {PDF}"));
    let broken = AttachmentRepair { previous: from("[[a.pdf]]"), ..base.clone() };
    assert_eq!(line(broken.clone()), format!("[[a.pdf]] (introuvable)  →  {PDF}"));
    assert_eq!(
        line(AttachmentRepair { legacy: from("[[a.pdf]]"), ..broken.clone() }),
        format!("pdf [[a.pdf]] (introuvable)  →  {PDF}")
    );
    assert_eq!(
        line(AttachmentRepair { legacy: from("[[b.pdf]]"), ..broken }),
        format!("pdf [[b.pdf]]  →  attachments; [[a.pdf]] (introuvable)  →  {PDF}")
    );
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
