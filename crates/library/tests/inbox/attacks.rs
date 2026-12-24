//! The vault fails, or the library is stopped, at each operation of each kind of work in turn. Whatever the
//! moment, no content is lost, a failure without details left everything as it was, and doing the work again
//! ends as if nothing had failed.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
    task::{Context, Waker},
};

use futures::FutureExt;
use library::{completion::Completed, metadata::fulltext::PdfCandidate};

use super::*;

const DOI: &str = "10.1000/xyz";
const KNOWN: &str = "---\r\ncitekey: k\r\ndoi: 10.1000/xyz # mine\r\n---\r\nMy notes.  \r\n";
const CLIP: &str = "\u{feff}---\r\nsource: https://news.example/story\r\ntitle: T # kept\r\n---\r\nbody  \r\n\r\n";
const DRAFT: &str = "---\ndoi: 10.1000/xyz\n---\nmine\n";
const PRINT: &str = "---\ncitekey: k\ntitle: Alpha Book\nauthors: [Ann Author]\n---\nMy notes on it.\n";
const KINDLE: &str = "---\nkindle-bookId: B1\nkindle-title: Alpha Book\nkindle-author: Ann Author\n---\n\
                      # Alpha\n\n## Highlights\n\nA thing. ^ref-1\n";

type Work = fn(&Setup) -> Result<(), LibraryError>;
type Files = Vec<(&'static str, String)>;

fn inbox(s: &Setup, file: &str) -> Result<(), LibraryError> {
    s.process(file, Mode::Automatic).map(drop)
}

fn completed(s: &Setup, note: &str) -> Result<(), LibraryError> {
    match run(s.completer.complete(&path(note), Mode::Asked)) {
        // It was done the first time.
        Err(LibraryError::NotFound(gone)) if gone == path(note) => Ok(()),
        done => done.map(|done| assert!(!matches!(done, Completed::NotFound(_)))),
    }
}

fn find_pdf(s: &Setup) -> Result<(), LibraryError> {
    let offer = run(s.full_text.search(&path("References/k.md")))?;
    let from = PdfCandidate { url: "https://repo.example/a.pdf".into(), ..offer.search.candidates[0].clone() };
    run(s.full_text.save(&offer, &from)).map(drop)
}

/// Each kind of work, the files it starts with, and the content that must never be lost.
fn works() -> Vec<(&'static str, Files, Vec<&'static str>, Work)> {
    let pdf = || pdf_file("a");
    vec![
        ("new", vec![("Inbox/a.pdf", pdf())], vec!["1.7 a"], |s| inbox(s, "Inbox/a.pdf")),
        ("attached", vec![("Inbox/a.pdf", pdf()), ("References/k.md", KNOWN.into())], vec!["1.7 a", "My notes"], |s| {
            inbox(s, "Inbox/a.pdf")
        }),
        ("clip", vec![("Inbox/c.md", CLIP.into())], vec!["body  \r\n\r\n", "T # kept"], |s| inbox(s, "Inbox/c.md")),
        ("draft", vec![("References/d.md", DRAFT.into())], vec!["mine\n"], |s| completed(s, "References/d.md")),
        (
            "kindle",
            vec![("References/K/a.md", KINDLE.into()), ("References/k.md", PRINT.into())],
            vec!["My notes on it.", "A thing. ^ref-1"],
            |s| completed(s, "References/K/a.md"),
        ),
        ("find", vec![("References/k.md", KNOWN.into())], vec!["My notes"], find_pdf),
    ]
}

fn start(files: &Files) -> Setup {
    let files: Vec<(&str, &str)> = files.iter().map(|(p, text)| (*p, text.as_str())).collect();
    let s = with_pdfs(&files, "doi:10.1000/xyz");
    let known = crossref(DOI, "Fresh Paper");
    s.answer(move |req| match req.url.as_str() {
        url if url.contains("news.example") => Reply::html("<title>T</title>"),
        url if url.ends_with("a.pdf") => Reply::bytes("application/pdf", b"%PDF-1.7 got\nstartxref\n0\n%%EOF"),
        url if url.starts_with("https://doi.org/") => {
            Reply::html(r#"<meta name="citation_pdf_url" content="https://repo.example/a.pdf">"#)
        }
        _ => known(req),
    });
    s
}

fn all(s: &Setup) -> BTreeMap<String, String> {
    s.paths().into_iter().map(|p| (p.clone(), s.text(&p))).collect()
}

/// Does each work with `strike` at its nth operation, for every n; then again without.
fn sweep(strike: impl Fn(&Setup) -> Result<(), LibraryError> + Copy + Send + Sync + 'static, again: bool) {
    for (name, files, kept, work) in works() {
        let whole = start(&files);
        work(&whole).unwrap();
        let whole = all(&whole);
        for n in 1.. {
            let s = Arc::new(start(&files));
            let (before, count, struck) = (all(&s), Arc::new(AtomicUsize::new(0)), Arc::downgrade(&s));
            let seen = count.clone();
            s.vault.before(move |_, _, _| {
                let s = struck.upgrade().filter(|_| seen.fetch_add(1, SeqCst) + 1 == n);
                s.map_or(Ok(()), |s| strike(&s))
            });
            let done = work(&s);
            let now = all(&s);
            for text in &kept {
                assert!(now.values().any(|t| t.contains(text)), "{name} {n}: {text:?} is lost, {done:?}");
            }
            match &done {
                Err(LibraryError::Cancelled) => {}
                Err(LibraryError::Io(why)) if why != "struck" => assert!(why.contains(".md"), "{name} {n}: {why}"),
                Err(_) => assert_eq!(now, before, "{name} {n}: {done:?} left something behind"),
                Ok(()) => {}
            }
            if count.load(SeqCst) < n {
                break;
            }
            if again {
                s.vault.before(|_, _, _| Ok(()));
                // Refused when the first time was enough.
                work(&s).ok();
                let texts = |files: &BTreeMap<String, String>| files.values().cloned().collect::<Vec<_>>();
                assert_eq!(texts(&all(&s)), texts(&whole), "{name} {n}: after {done:?}");
            }
        }
    }
}

#[test]
fn a_failure_at_any_moment_loses_nothing_and_the_work_can_be_done_again() {
    sweep(|_| Err(LibraryError::Io("struck".into())), true);
}

#[test]
fn a_stop_at_any_moment_leaves_the_vault_as_it_was_or_the_work_done() {
    sweep(
        |s| {
            s.library.cancel();
            Ok(())
        },
        false,
    );
}

/// Another program adds a line to a note at each operation in turn. Not right before a write: `edit_text` has
/// compared the note by then, and cannot see it.
#[test]
fn a_line_added_by_another_program_at_any_moment_is_never_lost() {
    const TYPED: &str = "\nTyped. ^ref-9\n";
    for (name, files, kept, work) in works() {
        for mark in kept.iter().filter(|mark| !mark.starts_with("1.7")) {
            for n in 1.. {
                let s = start(&files);
                let (count, added) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
                let (seen, did, mark) = (count.clone(), added.clone(), mark.to_string());
                s.vault.before(move |disk, op, _| {
                    if seen.fetch_add(1, SeqCst) + 1 == n && op != Op::Write {
                        let notes = disk.paths().into_iter().map(|p| (p.clone(), disk.text(&p).unwrap()));
                        let (note, text) = notes.into_iter().find(|(_, text)| text.contains(&mark)).unwrap();
                        disk.put(&note, text + TYPED);
                        did.store(1 + usize::from(op == Op::Trash), SeqCst);
                    }
                    Ok(())
                });
                let done = work(&s);
                // One added right before the note goes to the trash is in the trash.
                if added.load(SeqCst) == 1 || added.load(SeqCst) == 2 && s.vault.disk.trashed().is_empty() {
                    assert!(all(&s).values().any(|t| t.contains("Typed.")), "{name} {n}: {done:?} {:?}", all(&s));
                }
                if count.load(SeqCst) < n {
                    break;
                }
            }
        }
    }
}

/// The app drops the work at any of its waits; and no other work has to wait for its lookup or download.
#[test]
fn work_dropped_at_any_wait_leaves_the_vault_as_it_was() {
    let files = [("Inbox/a.pdf", pdf_file("a")), ("Inbox/c.md", CLIP.into()), ("References/d.md", DRAFT.into())];
    for (file, text) in files {
        for turns in 0.. {
            let s = start(&vec![(file, text.clone())]);
            let (library, known, before) = (s.library.clone(), crossref(DOI, "Fresh Paper"), all(&s));
            s.answer(move |req| {
                assert!(library.exclusive().now_or_never().is_some(), "the library is held during a lookup");
                if req.url.contains("news.example") { Reply::html("<title>T</title>") } else { known(req) }.after(2)
            });
            let p = path(file);
            let mut work = match file {
                "References/d.md" => s.completer.complete(&p, Mode::Automatic).map(|done| done.map(drop)).boxed(),
                _ => s.inbox.process(&p, Mode::Automatic).map(|done| done.map(drop)).boxed(),
            };
            let mut cx = Context::from_waker(Waker::noop());
            let ended = (0..turns).any(|_| work.poll_unpin(&mut cx).is_ready());
            drop(work);
            assert_eq!(all(&s) == before, !ended, "{file} {turns}");
            if ended {
                assert!(turns > 2);
                break;
            }
        }
    }
}

#[test]
fn a_very_large_clip_and_many_files_of_one_name_are_filed() {
    let body = "A line with [[a link]] and more.\n".repeat(150_000);
    let clip =
        format!("---\nurl: https://a.example\ntitle: Large\ndescription: {}\n---\n{body}", "word ".repeat(10_000));
    let s = with(&[("Inbox/large.md", &clip)]);
    s.answer(|_| Reply::status(503));
    let note = s.filed("Inbox/large.md");
    assert!(s.text(&note).ends_with(&body));
    let s = with(&[]);
    for n in 0..60 {
        s.vault.disk.put("Inbox/scan.pdf", pdf_file(&n.to_string()));
        s.filed("Inbox/scan.pdf");
    }
    assert_eq!((s.references().len(), s.paths().len()), (60, 120));
}
