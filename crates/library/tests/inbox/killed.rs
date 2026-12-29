//! The program is killed: from one operation on, nothing more is done, not even what would put things
//! back. Started again, the work ends as if it had not been.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

use library::maintenance::{apply_repair, check};

use super::*;

const KNOWN: &str = "---\ncitekey: k\ndoi: 10.1000/xyz\n---\nMy notes.\n";
const PRINT: &str = "---\ncitekey: k\ntitle: Alpha Book\nauthors: [Ann Author]\n---\nMy notes on it.\n";
const KINDLE: &str = "---\nkindle-sync:\n  bookId: B1\n  title: Alpha Book\n  author: Ann Author\n---\n\
                      # Alpha\n\n## Highlights\n\nA thing. ^ref-1\n";
const SYNCED: &str = "References/K/a.md";

fn started(files: &BTreeMap<String, String>) -> Setup {
    let files: Vec<(&str, &str)> = files.iter().map(|(p, text)| (p.as_str(), text.as_str())).collect();
    let s = with_pdfs(&files, "doi:10.1000/xyz");
    s.answer(crossref("10.1000/xyz", "Fresh Paper"));
    s
}

/// What the program does by itself: files the inbox, completes the Kindle note.
fn work(s: &Setup) -> Result<(), LibraryError> {
    for file in s.inbox.items()? {
        run(s.inbox.process(&file, Mode::Automatic))?;
    }
    if s.has(SYNCED) {
        run(s.completer.complete(&path(SYNCED), Mode::Automatic))?;
    }
    Ok(())
}

fn all(s: &Setup) -> BTreeMap<String, String> {
    s.paths().into_iter().map(|p| (p.clone(), s.text(&p))).collect()
}

/// Kills the program at each operation in turn. The work, done again, ends as usual; it says how often the
/// health check had to link a file that was moved but not linked yet.
fn repairs_after_each_kill(files: &[(&str, &str)]) -> usize {
    let files = files.iter().map(|(p, text)| (p.to_string(), text.to_string())).collect();
    let whole = started(&files);
    work(&whole).unwrap();
    let mut repaired = 0;
    for n in 1.. {
        let s = started(&files);
        let count = Arc::new(AtomicUsize::new(0));
        let seen = count.clone();
        s.vault.before(move |_, _, _| {
            let alive = seen.fetch_add(1, SeqCst) + 1 < n;
            if alive { Ok(()) } else { Err(LibraryError::Io("killed".into())) }
        });
        work(&s).ok();
        let again = started(&all(&s));
        work(&again).unwrap();
        for r in check(&again.library).unwrap().repairs {
            run(async { apply_repair(&again.library.exclusive().await.unwrap(), &r) }).unwrap();
            repaired += 1;
        }
        assert_eq!(all(&again), all(&whole), "killed at {n}");
        if count.load(SeqCst) < n {
            return repaired;
        }
    }
    unreachable!()
}

/// Between the move of a file and its link, nothing is left in the inbox to begin again from: the health
/// check finds the file by the name it was given, and offers the link.
#[test]
fn a_file_moved_but_not_linked_is_linked_by_the_repair_the_health_check_offers() {
    let pdf = pdf_file("a");
    assert!(repairs_after_each_kill(&[("Inbox/a.pdf", &pdf), ("References/k.md", KNOWN)]) > 0);
    assert!(repairs_after_each_kill(&[("Inbox/a.pdf", &pdf)]) > 0);
}

#[test]
fn a_kindle_note_half_taken_into_its_reference_is_taken_whole_the_next_time() {
    assert_eq!(repairs_after_each_kill(&[(SYNCED, KINDLE), ("References/k.md", PRINT)]), 0);
}

/// The Kindle note stays until the reference is where the Kindle plugin looks: the work can be done again.
#[test]
fn a_reference_that_cannot_move_keeps_the_kindle_note_out_of_the_trash() {
    let s = with(&[(SYNCED, KINDLE), ("References/k.md", PRINT)]);
    let refuse = |op| if op == Op::Rename { Err(LibraryError::Io("refused".into())) } else { Ok(()) };
    s.vault.before(move |_, op, _| refuse(op));
    let done = run(s.completer.complete(&path(SYNCED), Mode::Automatic));
    assert!(matches!(&done, Err(LibraryError::Io(why)) if why.contains("References/k.md")), "{done:?}");
    assert_eq!((s.paths(), s.vault.disk.trashed()), (vec![SYNCED.to_string(), "References/k.md".into()], vec![]));
    s.vault.before(|_, _, _| Ok(()));
    run(s.completer.complete(&path(SYNCED), Mode::Automatic)).unwrap();
    assert_eq!((s.paths(), s.vault.disk.trashed()), (vec!["References/K/k.md".to_string()], vec![SYNCED.to_string()]));
    assert_eq!(s.text("References/K/k.md").matches("A thing.").count(), 1);
}

/// The file the Kindle plugin wrote has the very name the reference takes.
#[test]
fn a_reference_takes_the_name_of_the_kindle_note_it_replaces() {
    let s = with(&[("References/K/k.md", KINDLE), ("References/k.md", PRINT)]);
    run(s.completer.complete(&path("References/K/k.md"), Mode::Automatic)).unwrap();
    assert_eq!(s.paths(), ["References/K/k.md"]);
    assert!(s.text("References/K/k.md").contains("My notes on it."));
}
