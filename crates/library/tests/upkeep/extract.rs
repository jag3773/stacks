use std::sync::Mutex;

use library::{
    annotations::{END_MARKER, START_MARKER},
    extract::{ExtractSummary, describe_extraction, extract, extract_from, notes_for},
    pdf::{AnnotatedPage, AnnotatedPdf, Opening, PdfReadError, PdfReader, RawAnnotation, TextItem},
    traits::LibraryError,
};

use super::*;

const NOTE: &str = "References/smith2020.md";
const PDF: &str = "References/attachments/smith2020.pdf";
const TEXT: &str = "---\ncitekey: smith2020\nstatus: reading # soon\npdf: \"[[smith2020.pdf]]\"\n---\n# Smith\n\nMy own thoughts.  \n\n## Annotations\n\nWritten under the heading by me.\n";

type Reading = Result<AnnotatedPdf, PdfReadError>;

struct Reader(Mutex<Reading>, Mutex<Vec<u8>>);

impl Reader {
    fn new(found: Reading) -> Reader {
        Reader(Mutex::new(found), Mutex::default())
    }
}

impl PdfReader for Reader {
    fn opening(&self, _: &[u8], _: usize) -> Result<Opening, PdfReadError> {
        unreachable!("the front page is not asked for")
    }
    fn annotations(&self, pdf: &[u8]) -> Reading {
        *self.1.lock().unwrap() = pdf.to_vec();
        self.0.lock().unwrap().clone()
    }
}

fn marked(index: usize, y: f64, text: &str, color: [u8; 3], contents: &str) -> (TextItem, RawAnnotation) {
    let item = TextItem {
        text: text.into(),
        transform: [12., 0., 0., 12., 72., y],
        width: 220.,
        height: 12.,
        ends_line: true,
        font: 0,
    };
    let (top, bottom) = (y + 12., y - 5.);
    let mark = RawAnnotation {
        index,
        subtype: "Highlight".into(),
        rect: [70., bottom, 300., top],
        quads: vec![[70., top, 300., top, 70., bottom, 300., bottom]],
        color: Some(color),
        contents: contents.into(),
        in_reply_to: None,
    };
    (item, mark)
}

fn pdf(marks: Vec<(TextItem, RawAnnotation)>) -> Reading {
    let (items, annotations): (Vec<_>, Vec<_>) = marks.into_iter().unzip();
    let page = AnnotatedPage { number: 1, annotations, items, ..AnnotatedPage::default() };
    Ok(AnnotatedPdf { page_count: 1, pages: vec![page] })
}

fn two() -> Reading {
    pdf(vec![
        marked(0, 700., "A sentence worth keeping.", [255, 212, 0], "Key point"),
        marked(1, 600., "Another one for later.", [94, 178, 54], ""),
    ])
}

fn reference() -> Setup {
    with(&[(NOTE, TEXT), (PDF, "%PDF")])
}

fn go(s: &Setup, found: Reading) -> Result<ExtractSummary, LibraryError> {
    extract(&s.library, &Reader::new(found), &path(NOTE))
}

#[test]
fn the_section_goes_under_the_heading_with_the_count_and_the_day_and_the_users_text_stays() {
    let s = reference();
    let r = go(&s, two()).unwrap();
    assert_eq!((r.count, r.changed), (2, true));
    let text = s.text(NOTE);
    let (before, rest) = text.split_once(START_MARKER).unwrap();
    let (section, after) = rest.split_once(END_MARKER).unwrap();
    let properties = "---\ncitekey: smith2020\nstatus: reading # soon\npdf: \"[[smith2020.pdf]]\"\nhighlights: 2\nlast_highlighted: 2026-01-31\n---\n";
    assert_eq!(before, format!("{properties}# Smith\n\nMy own thoughts.  \n\n## Annotations\n\n"));
    assert_eq!(after, "\n\nWritten under the heading by me.\n");
    assert!(section.starts_with("\n### Page 1\n"), "{section}");
    let quote = "> [!quote] Quote · [[smith2020.pdf#page=1|p. 1]]\n> A sentence worth keeping.\n>\n> > [!note] Comment\n> > Key point\n";
    assert!(section.contains(quote), "{section}");
    let tip = "> [!tip] Follow up · [[smith2020.pdf#page=1|p. 1]]\n> Another one for later.\n";
    assert!(section.contains(tip), "{section}");

    let writes = s.vault.disk.log().len();
    assert!(!go(&s, two()).unwrap().changed);
    assert_eq!((s.text(NOTE), s.vault.disk.log().len()), (text, writes));

    let fewer = go(&s, pdf(vec![marked(0, 600., "Another one for later.", [255, 0, 0], "")])).unwrap();
    assert_eq!(fewer.count, 1);
    let text = s.text(NOTE);
    assert!(!text.contains("A sentence worth keeping") && text.contains("Written under the heading by me."));
    assert_eq!(s.prop(NOTE, "highlights").as_deref(), Some("1"));
}

#[test]
fn the_status_after_extraction_only_moves_forward() {
    let s = setup(&[(NOTE, TEXT), (PDF, "")], |s| s.status_after_extraction = "processed".into());
    go(&s, two()).unwrap();
    assert_eq!(s.prop(NOTE, "status").as_deref(), Some("processed"));
    s.vault.disk.put(NOTE, s.text(NOTE).replace("status: processed", "status: shelved"));
    let mut settings = (*s.library.settings()).clone();
    settings.color_map = "default: quote".into();
    s.library.set_settings(settings);
    assert!(go(&s, two()).unwrap().changed);
    assert_eq!(s.prop(NOTE, "status").as_deref(), Some("shelved"), "it comes after processed");
}

#[test]
fn the_status_moves_even_when_the_annotations_are_already_there() {
    let s = reference();
    go(&s, two()).unwrap();
    let mut settings = (*s.library.settings()).clone();
    settings.status_after_extraction = "processed".into();
    s.library.set_settings(settings);
    let r = go(&s, two()).unwrap();
    assert_eq!((r.changed, s.prop(NOTE, "status").as_deref()), (false, Some("processed")));
}

#[test]
fn a_pdf_without_annotations_leaves_a_note_without_a_section_untouched() {
    let s = setup(&[(NOTE, TEXT), (PDF, "")], |s| s.status_after_extraction = "processed".into());
    assert_eq!(go(&s, pdf(Vec::new())).unwrap().count, 0);
    assert_eq!(s.text(NOTE), TEXT, "not even its status: there is nothing to review");
}

#[test]
fn a_note_without_a_pdf_and_a_pdf_that_cannot_be_read_say_so() {
    let s = reference();
    s.vault.disk.put("References/bare.md", "---\ncitekey: bare\n---\n");
    let bare = extract(&s.library, &Reader::new(two()), &path("References/bare.md"));
    assert_eq!(bare, Err(LibraryError::Invalid("bare has no PDF in its attachments property.".into())));
    let why = go(&s, Err(PdfReadError::Encrypted)).unwrap_err().to_string();
    assert_eq!(why, "smith2020.pdf is password-protected; remove the password to extract annotations.");
    assert_eq!(s.text(NOTE), TEXT);
}

#[test]
fn a_note_of_windows_keeps_its_bytes_and_its_mark() {
    let mine = format!("\u{feff}{}", TEXT.replace('\n', "\r\n"));
    let s = with(&[(NOTE, &mine), (PDF, "%PDF")]);
    go(&s, two()).unwrap();
    let text = s.text(NOTE);
    let (before, rest) = text.split_once(START_MARKER).unwrap();
    let after = rest.split_once(END_MARKER).unwrap().1;
    let gained = "highlights: 2\r\nlast_highlighted: 2026-01-31\r\n";
    assert_eq!(format!("{}{}", before.replace(gained, "").trim_end_matches("\n\n"), after), mine);
    assert!(!go(&s, two()).unwrap().changed);
    assert_eq!(s.text(NOTE), text);
}

#[test]
fn a_copy_just_brought_back_is_read_in_place_of_the_file() {
    let s = reference();
    let reader = Reader::new(two());
    extract_from(&s.library, &reader, &path(NOTE), &path(PDF), b"newer").unwrap();
    assert_eq!(*reader.1.lock().unwrap(), b"newer");
    extract(&s.library, &reader, &path(NOTE)).unwrap();
    assert_eq!(*reader.1.lock().unwrap(), b"%PDF");
}

#[test]
fn what_the_user_saves_meanwhile_is_kept() {
    let s = reference();
    let once = Mutex::new(true);
    s.vault.after_read(move |disk, p| {
        if p.as_str() == NOTE && std::mem::take(&mut *once.lock().unwrap()) {
            disk.put(NOTE, TEXT.replace("My own thoughts.", "My newer thoughts."));
        }
    });
    go(&s, two()).unwrap();
    let text = s.text(NOTE);
    assert!(text.contains("My newer thoughts.") && text.contains("A sentence worth keeping."), "{text}");
}

fn other_pdf() -> String {
    TEXT.replace("smith2020.pdf", "other.pdf")
}

const TOLD: &str =
    "The PDF of smith2020 is another one since: the highlights of smith2020.pdf were not written in the note";

struct Switching<'a>(&'a Setup, Reader);

impl PdfReader for Switching<'_> {
    fn opening(&self, pdf: &[u8], pages: usize) -> Result<Opening, PdfReadError> {
        self.1.opening(pdf, pages)
    }
    fn annotations(&self, pdf: &[u8]) -> Reading {
        self.0.vault.disk.put(NOTE, other_pdf());
        self.1.annotations(pdf)
    }
}

#[test]
fn the_highlights_of_one_pdf_are_not_written_as_those_of_another() {
    let s = with(&[(NOTE, TEXT), (PDF, "%PDF"), ("References/attachments/other.pdf", "%PDF other")]);
    for given in [false, true] {
        s.vault.disk.put(NOTE, TEXT);
        let reader = Switching(&s, Reader::new(two()));
        let done = if given {
            extract_from(&s.library, &reader, &path(NOTE), &path(PDF), b"newer")
        } else {
            extract(&s.library, &reader, &path(NOTE))
        };
        assert_eq!(s.text(NOTE), other_pdf());
        assert_eq!(done.unwrap_err().to_string(), TOLD);
    }
}

#[test]
fn a_second_try_looks_at_the_pdf_again_and_the_replaced_file_still_comes_back() {
    let s = with(&[(NOTE, TEXT), (PDF, "%PDF"), ("References/attachments/other.pdf", "%PDF other")]);
    let (library, kept) = s.library.keeping();
    let turn = run(library.exclusive()).unwrap();
    turn.replace_file(&path(PDF), b"%PDF", b"newer", Some(&kept)).unwrap();
    drop(turn);
    let once = Mutex::new(true);
    s.vault.after_read(move |disk, p| {
        if p.as_str() == NOTE && std::mem::take(&mut *once.lock().unwrap()) {
            disk.put(NOTE, other_pdf());
        }
    });
    let done = extract_from(&library, &Reader::new(two()), &path(NOTE), &path(PDF), b"newer");
    assert_eq!(s.text(NOTE), other_pdf());
    assert_eq!(done.unwrap_err().to_string(), TOLD);
    let back = run(async { kept.take_back(&s.library.exclusive().await.unwrap()) });
    assert_eq!((back.restored, back.left), (vec![path(PDF)], vec![]));
    assert_eq!(s.text(PDF), "%PDF");
}

#[test]
fn a_failure_leaves_the_note_as_it_was() {
    let s = reference();
    s.vault.disk.fail_once(Op::Write, NOTE, LibraryError::Io("disk".into()));
    assert_eq!(go(&s, two()), Err(LibraryError::Io("disk".into())));
    assert_eq!(s.text(NOTE), TEXT, "the section, its count and its day are one write");
    let broken = TEXT.replace("status: reading # soon", "status: [reading");
    s.vault.disk.put(NOTE, &broken);
    assert!(go(&s, two()).is_err());
    assert_eq!(s.text(NOTE), broken);
    s.vault.disk.put(NOTE, TEXT);
    s.library.cancel();
    assert_eq!(go(&s, two()), Err(LibraryError::Cancelled));
    assert_eq!(s.text(NOTE), TEXT);
}

#[test]
fn the_notes_of_a_pdf_come_with_those_it_is_the_pdf_of_first() {
    let s = with(&[
        ("References/a.md", "---\nattachments: [\"[[other.pdf]]\", \"[[smith2020.pdf]]\"]\n---\n"),
        ("References/b.md", "---\nattachments: [\"[[smith2020.pdf]]\"]\n---\n"),
        ("References/c.md", "---\ncitekey: c\n---\n[[smith2020.pdf]]"),
        (PDF, ""),
        ("References/attachments/other.pdf", ""),
    ]);
    assert_eq!(notes_for(&s.library, &path(PDF)).unwrap(), ["References/b.md", "References/a.md"].map(path));
}

#[test]
fn what_extraction_did_is_said_in_one_line() {
    let summary = |count, changed| ExtractSummary {
        note: path(NOTE),
        pdf: path(PDF),
        count,
        changed,
        skipped: 0,
        pages_without_text: Vec::new(),
    };
    let say = |r: ExtractSummary| describe_extraction(&r);
    assert_eq!(say(summary(0, false)), "no highlights or comments found in smith2020.pdf.");
    assert_eq!(say(summary(1, true)), "1 annotation written to smith2020.");
    assert_eq!(say(summary(2, false)), "smith2020 is up to date (2 annotations).");
    let scan = ExtractSummary { skipped: 1, pages_without_text: vec![2, 5], ..summary(2, true) };
    assert_eq!(
        say(scan),
        "2 annotations written to smith2020; pages 2, 5 have no text layer (scanned?), so those highlights are \
         embedded as page images; 1 other annotation (drawings, shapes, or replies to them) skipped."
    );
}
