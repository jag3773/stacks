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
    assert_eq!(told(Outcome::NoUrl), "No URL found in orchard.epub; left in the inbox.");
    assert_eq!(told(Outcome::NotWaiting), "");
    let french = "Aucune adresse web dans orchard.epub ; laissé dans la boîte de réception.";
    assert_eq!(Outcome::NoUrl.message(&item).unwrap(), french);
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
