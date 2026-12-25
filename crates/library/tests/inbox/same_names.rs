//! Files of the inbox named like others of the vault, and paths in other letters than the disk's.

use library::traits::VaultAccess;

use super::*;

const NOTE: &str = "References/smith2020.md";
const FILED: &str = "References/attachments/smith2020.pdf";

/// A link by name reaches the shorter path: the new file, until it moves.
#[test]
fn a_file_named_like_a_filed_one_does_not_take_its_links() {
    let note = "---\ncitekey: smith2020\ndoi: 10.1000/x\nattachments: [\"[[smith2020.pdf]]\"]\n---\n";
    let daily = "Read [[smith2020.pdf#page=3]].\n";
    let (old, new) = (pdf_file("old"), pdf_file("annotated"));
    let s =
        with_pdfs(&[(NOTE, note), (FILED, &old), ("Inbox/smith2020.pdf", &new), ("Daily.md", daily)], "doi:10.1000/x");
    s.answer(crossref("10.1000/x", "X"));
    assert_eq!(s.filed("Inbox/smith2020.pdf"), NOTE);
    assert_eq!(s.text("Daily.md"), daily);
    assert_eq!(s.list(NOTE, "attachments"), ["[[smith2020.pdf]]", "[[smith2020 1.pdf]]"]);
    assert_eq!((s.text(FILED), s.text("References/attachments/smith2020 1.pdf")), (old, new));
}

#[test]
fn a_clip_named_like_a_note_does_not_take_its_links() {
    let clip = "---\nurl: https://a.example\ntitle: Grain Towers\n---\n";
    let daily = "See [[Silos]].\n";
    let s = with(&[("Notes/Work/Silos.md", "mine"), ("Inbox/Silos.md", clip), ("Daily.md", daily)]);
    s.answer(page("<title>Grain Towers</title>"));
    s.filed("Inbox/Silos.md");
    assert_eq!(s.text("Daily.md"), daily);
}

/// The user gave the file its name; the same one comes again under it.
#[test]
fn the_same_file_under_the_name_the_user_gave_it_is_known() {
    let note = "---\ncitekey: smith2020\ndoi: 10.1000/x\nattachments: [\"[[paper.pdf]]\"]\n---\n";
    let same = pdf_file("same");
    let filed = "References/attachments/paper.pdf";
    let s = with_pdfs(&[(NOTE, note), (filed, &same), ("Inbox/paper.pdf", &same)], "doi:10.1000/x");
    s.answer(crossref("10.1000/x", "X"));
    assert_eq!(s.automatic("Inbox/paper.pdf"), Outcome::AlreadyFiled(path(filed)));
    assert!(s.vault.disk.log().is_empty());
}

/// "references" as the inbox of a library in "References" would file every note again.
#[test]
fn an_inbox_that_is_the_library_in_other_letters_is_off() {
    let files = [("References/a.md", "---\nurl: https://a.example\n---\n")];
    let s = setup_with(&files, Arc::new(FakePdf(None)), |s| {
        s.inbox_folder = "References".to_string();
        s.references_folder = "references".to_string();
        s.attachments_folder = "Files".to_string();
    });
    assert!(!s.inbox.accepts(&path("References/a.md")));
}

fn scan_filed_there() -> (Setup, String, String) {
    let there = with(&[("Inbox/scan.pdf", &pdf_file("scan"))]);
    let note = there.filed("Inbox/scan.pdf");
    let text = there.text(&note);
    (there, note, text)
}

/// A small note often syncs before its large file. The file names no source to know the note by.
#[test]
fn a_note_that_synced_before_its_file_gets_the_file() {
    let (there, note, text) = scan_filed_there();
    let here = with(&[("Inbox/scan.pdf", &pdf_file("scan")), (&note, &text)]);
    here.vault.freeze_index();
    assert_eq!(here.filed("Inbox/scan.pdf"), note);
    assert_eq!((here.paths(), here.text(&note)), (there.paths(), text));
}

/// Killed between making the note and moving the file.
#[test]
fn a_note_left_without_its_file_gets_it_at_the_next_start() {
    let (there, note, text) = scan_filed_there();
    let bare: String =
        text.lines().filter(|l| !l.contains("attachments") && !l.contains("[[")).map(|l| format!("{l}\n")).collect();
    assert_ne!(bare, text);
    let here = with(&[("Inbox/scan.pdf", &pdf_file("scan")), (&note, &bare)]);
    assert_eq!(here.filed("Inbox/scan.pdf"), note);
    assert_eq!(here.paths(), there.paths());
    // Another file of the same name is another source.
    here.vault.disk.put("Inbox/scan.pdf", pdf_file("another"));
    assert_ne!(here.filed("Inbox/scan.pdf"), note);
}

/// Another program made that note, finds the file taken, and takes its note back before the file is linked.
#[test]
fn a_file_whose_note_goes_away_while_it_is_filed_gets_a_note() {
    let (there, note, text) = scan_filed_there();
    let bare: String =
        text.lines().filter(|l| !l.contains("attachments") && !l.contains("[[")).map(|l| format!("{l}\n")).collect();
    let here = with(&[("Inbox/scan.pdf", &pdf_file("scan")), (&note, &bare)]);
    let made = path(&note);
    here.vault.before(move |disk, op, p| match op {
        Op::Rename if *p == path("Inbox/scan.pdf") && disk.trashed().is_empty() => disk.trash(&made),
        _ => Ok(()),
    });
    assert_eq!(here.filed("Inbox/scan.pdf"), note);
    assert_eq!((here.paths(), here.text(&note)), (there.paths(), text));
}

/// The index can miss the file just filed; its note is not waiting for one.
#[test]
fn a_note_whose_file_the_index_does_not_know_yet_is_not_given_another() {
    let s = with(&[("Inbox/scan.pdf", &pdf_file("one"))]);
    let first = s.filed("Inbox/scan.pdf");
    let bare = s.vault.properties(&path(&first)).unwrap();
    assert!(!bare.is_empty());
    s.vault.freeze_index();
    s.vault.disk.put("Inbox/scan.pdf", pdf_file("two"));
    assert_ne!(s.filed("Inbox/scan.pdf"), first);
}
