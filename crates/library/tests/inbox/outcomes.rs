//! The whole inbox at once, and what the user is told.

use logic::lang::in_english;

use super::*;

#[test]
fn the_messages_say_what_became_of_a_file() {
    let item = path("Inbox/orchard.epub");
    let (note, file) = (path("References/o2019.md"), path("References/attachments/o2019.epub"));
    let told = |o: Outcome| in_english(|| o.message(&item)).unwrap_or_default();
    let created = Outcome::Created { note: note.clone(), file: file.clone(), source: "Open Library".into() };
    assert_eq!(told(created), "Created o2019 from Open Library");
    let attached = Outcome::Attached { note: note.clone(), file: file.clone() };
    assert_eq!(told(attached), "Attached orchard.epub to existing o2019");
    assert_eq!(told(Outcome::Filed(note.clone())), "Filed o2019");
    assert_eq!(told(Outcome::Duplicate(note)), "orchard.epub matches existing o2019; left in the inbox.");
    let already = "orchard.epub is already filed as References/attachments/o2019.epub; left in the inbox.";
    assert_eq!(told(Outcome::AlreadyFiled(file)), already);
    assert!(told(Outcome::Incomplete).starts_with("orchard.epub looks incomplete"));
    assert!(told(Outcome::Offline).starts_with("Couldn't reach the network for orchard.epub"));
    let clip = path("Inbox/clip.md");
    let none = in_english(|| Outcome::NoUrl.message(&clip)).unwrap();
    assert_eq!(none, "No web address in clip.md; left in the inbox. Open it to add its address, then file it again.");
    assert_eq!(told(Outcome::NotWaiting), "");
    let french = "Aucune adresse web dans clip.md ; laissé dans la boîte de réception. Ouvrez-le pour ajouter son adresse, puis rangez-le de nouveau.";
    assert_eq!(Outcome::NoUrl.message(&clip).unwrap(), french);
}

#[test]
fn the_command_goes_through_the_inbox_and_one_failure_does_not_stop_it() {
    let (a, b) = (pdf_file("a"), pdf_file("b"));
    let s = with(&[("Inbox/a.pdf", &a), ("Inbox/b.pdf", &b), ("Inbox/no-url.md", "text"), ("Inbox/other.txt", "x")]);
    s.vault.disk.fail_once(Op::Rename, "Inbox/a.pdf", LibraryError::Io("busy".into()));
    let mut seen = Vec::new();
    let tally =
        run(s.inbox.process_all(Mode::Asked, |file, done| seen.push((file.to_string(), done.is_ok())))).unwrap();
    assert_eq!((tally.done, tally.total), (1, 3));
    let expected = [("Inbox/a.pdf", false), ("Inbox/b.pdf", true), ("Inbox/no-url.md", true)];
    assert_eq!(seen, expected.map(|(p, ok)| (p.to_string(), ok)));
    assert_eq!(in_english(|| tally.message()), "Processed 1 of 3 inbox items.");
    let empty = run(with(&[]).inbox.process_all(Mode::Asked, |_, _| {})).unwrap();
    assert_eq!(in_english(|| empty.message()), "The inbox is empty.");
}

#[test]
fn a_stopped_library_ends_the_round() {
    let s = with(&[("Inbox/a.pdf", &pdf_file("a")), ("Inbox/b.pdf", &pdf_file("b"))]);
    let library = s.library.clone();
    let mut seen = 0;
    let done = run(s.inbox.process_all(Mode::Asked, |_, _| {
        seen += 1;
        library.cancel();
    }));
    assert_eq!((done, seen), (Err(LibraryError::Cancelled), 1));
    assert!(s.has("Inbox/b.pdf"));
}

/// A reader that knows no password and mends nothing: it reads the PDFs that say `good`.
struct Picky;

impl PdfReader for Picky {
    fn opening(&self, pdf: &[u8], _: usize) -> Result<Opening, PdfReadError> {
        let has = |word: &str| pdf.windows(word.len()).any(|part| part == word.as_bytes());
        match (has("good"), has("locked")) {
            (true, _) => Ok(Opening::default()),
            (_, true) => Err(PdfReadError::Encrypted),
            _ => Err(PdfReadError::Unreadable("no reader".into())),
        }
    }

    fn annotations(&self, _: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        Ok(AnnotatedPdf::default())
    }
}

/// Plan, task 15, step 4.
#[test]
fn inbox_skips_bad_file_and_files_the_rest() {
    let files = [("a", "good a"), ("b", "locked"), ("c", "bad"), ("d", "good d")]
        .map(|(name, text)| (format!("Inbox/{name}.pdf"), pdf_file(text)));
    let files: Vec<_> = files.iter().map(|(p, text)| (p.as_str(), text.as_str())).collect();
    for mode in [Mode::Automatic, Mode::Asked] {
        let s = setup_with(&files, Arc::new(Picky), |_| {});
        let mut told = Vec::new();
        let tell = |file: &VaultPath, done: &Result<Outcome, LibraryError>| {
            let done = done.as_ref().unwrap();
            assert!(!done.is_worth_retrying());
            told.push((done.note().is_some(), done.message(file).unwrap()));
        };
        let tally = run(s.inbox.process_all(mode, tell)).unwrap();
        assert_eq!((tally.done, tally.total), (2, 4));
        assert_eq!(told.iter().map(|(filed, _)| *filed).collect::<Vec<_>>(), [true, false, false, true]);
        assert_eq!(told[1].1, "b.pdf est protégé par un mot de passe ; laissé dans la boîte de réception.");
        let unread = "c.pdf n'a pas pu être lu comme un PDF (no reader) ; laissé dans la boîte de réception.";
        assert_eq!(told[2].1, unread);
        assert!(s.has("Inbox/b.pdf") && s.has("Inbox/c.pdf") && !s.has("Inbox/a.pdf") && !s.has("Inbox/d.pdf"));
        assert_eq!(s.references().len(), 2);
    }
}

/// The app runs all of this on its background threads.
#[test]
fn the_work_can_go_to_any_thread() {
    fn any_thread<T: Send>(_: T) {}
    let s = with(&[]);
    let p = path("a.md");
    any_thread(s.inbox.process(&p, Mode::Asked));
    any_thread(s.completer.complete(&p, Mode::Asked));
    any_thread(s.full_text.search(&p));
}
