//! Notes of the Kindle Highlights plugin, completed as references: `kindle.test.ts`.

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

use library::{batch::BatchAction, batch_actions::BatchActions, completion::Completed, traits::VaultAccess};

use super::*;

const NOTE: &str = "References/Kindle/Accelerate.md";
const REF: &str = "References/forsgrenAccelerate2018.md";
const SECTION: &str = "## Kindle highlights\n\nSpeed depends on stability. ^ref-11111\n\n---\n\n\
                       Measure outcomes, not output. ^ref-22222\n\n---\n";

/// A note as the Kindle plugin writes it, with more properties before its own.
fn kindle(more: &str) -> String {
    format!(
        "---\n{more}kindle-bookId: B07B9F83WM-1\nkindle-title: \"Accelerate: The Science of Lean Software\"\n\
         kindle-author: Nicole Forsgren PhD, Jez Humble, and Gene Kim\nkindle-highlightsCount: 2\n---\n\
         # Accelerate\n\n{SECTION}"
    )
}

/// Open Library finds the book by its title, and knows this ISBN.
fn catalogue(isbn: &'static str) -> impl Fn(&Request) -> Reply + Send + Sync {
    move |req| {
        let authors = r#"[{"name": "Nicole Forsgren"}, {"name": "Jez Humble"}, {"name": "Gene Kim"}]"#;
        match req.url.as_str() {
            url if url.starts_with("https://openlibrary.org/search.json") => Reply::json(&format!(
                r#"{{"docs": [{{"title": "Accelerate", "author_name": ["Nicole Forsgren"], "isbn": ["{isbn}"]}}]}}"#
            )),
            url if url.contains("openlibrary.org/api/books") => Reply::json(&format!(
                r#"{{"ISBN:{isbn}": {{"title": "Accelerate", "authors": {authors}, "publish_date": "2018"}}}}"#
            )),
            _ => Reply::status(404),
        }
    }
}

fn complete(s: &Setup, note: &str, mode: Mode) -> Completed {
    run(s.completer.complete(&path(note), mode)).unwrap()
}

fn done(completed: Completed) -> String {
    match completed {
        Completed::Done { note, .. } => note.to_string(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_kindle_note_with_an_isbn_is_completed_in_place() {
    let s = with(&[(NOTE, &kindle("isbn: \"9781942788331\"\n"))]);
    s.answer(catalogue("9781942788331"));
    let note = done(complete(&s, NOTE, Mode::Automatic));
    assert_eq!(note, "References/Kindle/forsgrenAccelerate2018.md", "it stays in the Kindle plugin's folder");
    assert_eq!(s.prop(&note, "citekey"), "forsgrenAccelerate2018");
    assert_eq!(s.prop(&note, "kindle-bookId"), "B07B9F83WM-1");
    assert!(s.text(&note).ends_with(&format!("---\n# Accelerate\n\n{SECTION}")));
}

#[test]
fn a_kindle_note_for_a_book_in_the_library_goes_into_that_reference() {
    // The library has the print edition; the Kindle edition's ISBN is another one.
    let print = "---\ncitekey: forsgrenAccelerate2018\ntitle: \"Accelerate: the science behind DevOps\"\n\
                 authors: [\"[[Nicole Forsgren]]\", \"[[Jez Humble]]\"]\nisbn: 978-1-942788-33-1\nstatus: processed\n---\n\
                 # Accelerate\n\nMy notes on it.\n";
    let s = with(&[(REF, print), (NOTE, &kindle("isbn: \"9781942788355\"\n"))]);
    s.answer(catalogue("9781942788355"));
    let moved = "References/Kindle/forsgrenAccelerate2018.md";
    let title = "Accelerate: The Science of Lean Software".to_string();
    let merged = Completed::Merged { note: path(moved), title, in_library: true };
    assert_eq!(complete(&s, NOTE, Mode::Automatic), merged);
    assert_eq!(s.paths(), [moved]);
    assert_eq!(s.vault.disk.trashed(), [NOTE]);
    let get = |key| s.prop(moved, key);
    assert_eq!((get("kindle-bookId"), get("kindle-highlightsCount")), ("B07B9F83WM-1".into(), "2".into()));
    assert_eq!((get("isbn"), get("status")), ("978-1-942788-33-1".into(), "processed".into()));
    let text = s.text(moved);
    assert!(text.contains("My notes on it.\n\n## Kindle highlights\n\nSpeed depends on stability."), "{text}");
    assert!(text.contains("^ref-11111"));
}

#[test]
fn a_kindle_note_without_isbn_is_found_by_its_title_and_author() {
    let s = with(&[(NOTE, &kindle(""))]);
    s.answer(catalogue("9781942788331"));
    let note = done(complete(&s, NOTE, Mode::Automatic));
    assert_eq!(note, "References/Kindle/forsgrenAccelerate2018.md");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("isbn"), get("year"), get("type")), ("9781942788331".into(), "2018".into(), "book".into()));
}

#[test]
fn a_kindle_note_no_catalogue_knows_is_completed_from_the_kindle_plugin_s_details() {
    let s = with(&[(NOTE, &kindle(""))]);
    let note = done(complete(&s, NOTE, Mode::Automatic));
    assert_eq!(s.prop(&note, "type"), "book");
    assert_eq!(s.list(&note, "authors"), ["[[Nicole Forsgren]]", "[[Jez Humble]]", "[[Gene Kim]]"]);
    assert!(s.prop(&note, "citekey").starts_with("forsgrenAccelerate"));
}

#[test]
fn a_note_outside_the_library_or_without_anything_to_look_up_is_not_touched() {
    let s = with(&[("Kindle/Accelerate.md", &kindle("")), ("References/Plain.md", "---\ntitle: Plain\n---\n")]);
    for note in ["Kindle/Accelerate.md", "References/Plain.md"] {
        assert!(!s.completer.awaits(&path(note)));
        assert_eq!(complete(&s, note, Mode::Automatic), Completed::NotWaiting);
    }
    assert!(s.urls().is_empty() && s.vault.disk.log().is_empty());
}

#[test]
fn a_kindle_note_waits_when_the_catalogues_cannot_be_reached_or_ask_to_wait() {
    let note = kindle("isbn: \"9781942788331\"\n");
    let s = with(&[(NOTE, &note)]);
    s.offline();
    let title = || "Accelerate: The Science of Lean Software".to_string();
    assert_eq!(complete(&s, NOTE, Mode::Automatic), Completed::Unreachable(title()));
    assert_eq!(s.text(NOTE), note);
    let note = kindle("");
    s.vault.disk.put(NOTE, &note);
    let search = |url: &str| url.starts_with("https://openlibrary.org/search.json");
    s.answer(move |req| Reply::status(if search(&req.url) { 429 } else { 404 }));
    assert_eq!(complete(&s, NOTE, Mode::Automatic), Completed::Unreachable(title()));
    assert_eq!(s.text(NOTE), note);
}

/// A network that counts how many requests are under way together.
#[derive(Default)]
struct Busy {
    now: AtomicUsize,
    most: AtomicUsize,
    sent: AtomicUsize,
}

impl Http for Busy {
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            self.sent.fetch_add(1, SeqCst);
            self.most.fetch_max(self.now.fetch_add(1, SeqCst) + 1, SeqCst);
            let answer = FakeHttp::new(|_| Reply::status(404).after(5)).send(req).await;
            self.now.fetch_sub(1, SeqCst);
            answer
        })
    }
}

#[test]
fn notes_are_looked_up_one_at_a_time() {
    let beta = kindle("").replace("B07B9F83WM-1", "B-1").replace("Accelerate: The", "Beta: The");
    let isbn = |n: &str| format!("---\nisbn: \"{n}\"\n---\n");
    let pairs = [[kindle(""), beta], [isbn("9781942788331"), isbn("9780060652920")]];
    for [a, b] in pairs {
        let s = with(&[("References/A.md", &a), ("References/B.md", &b)]);
        let http = Arc::new(Busy::default());
        let completer = Completer::new(s.library.clone(), http.clone());
        let clone = completer.clone();
        let (a, b) = (path("References/A.md"), path("References/B.md"));
        let work =
            async { futures::join!(completer.complete(&a, Mode::Automatic), clone.complete(&b, Mode::Automatic)) };
        let (a, b) = run(work);
        assert!(a.is_ok() && b.is_ok());
        assert!(http.sent.load(SeqCst) >= 2);
        assert_eq!(http.most.load(SeqCst), 1);
    }
}

#[test]
fn the_command_on_a_kindle_note_outside_the_library_says_what_the_kindle_plugin_will_do() {
    let known = "---\ncitekey: forsgrenAccelerate2018\ntitle: Accelerate\nauthors: [\"[[Nicole Forsgren]]\"]\n---\n";
    let s = with(&[(REF, known), ("Kindle/Accelerate.md", &kindle(""))]);
    let settings = s.library.settings();
    let merged = complete(&s, "Kindle/Accelerate.md", Mode::Asked);
    let message = logic::lang::in_english(|| merged.message(&settings)).unwrap();
    assert!(message.contains("outside References") && message.contains("won't find it"), "{message}");
    assert_eq!(s.paths(), [REF], "the reference stays in the library");
    assert_eq!(s.prop(REF, "kindle-bookId"), "B07B9F83WM-1");

    let s = with(&[("Kindle/Accelerate.md", &kindle(""))]);
    let completed = complete(&s, "Kindle/Accelerate.md", Mode::Asked);
    let message = logic::lang::in_english(|| completed.message(&settings)).unwrap();
    assert!(message.contains("out of the Kindle plugin's folder"), "{message}");
    assert!(done(completed).starts_with("References/forsgrenAccelerate"));
}

/// Highlights synced during the lookup would go to the trash unseen.
#[test]
fn highlights_synced_during_the_lookup_are_not_lost() {
    let known = "---\ncitekey: forsgrenAccelerate2018\ntitle: Accelerate\nauthors: [\"[[Nicole Forsgren]]\"]\n---\n";
    let s = with(&[(REF, known), (NOTE, &kindle(""))]);
    let (vault, more) = (s.vault.clone(), kindle("") + "\nNew one. ^ref-33333\n");
    s.answer(move |_| {
        vault.disk.put(NOTE, &more);
        Reply::status(404)
    });
    let Completed::Merged { note, .. } = complete(&s, NOTE, Mode::Automatic) else { panic!() };
    assert!(s.vault.read(&note).unwrap().contains("^ref-33333"));
}

/// The highlights of one book must not go into the reference of another.
#[test]
fn a_kindle_note_that_became_another_book_during_the_lookup_is_left() {
    let known = "---\ncitekey: forsgrenAccelerate2018\ntitle: Accelerate\nauthors: [\"[[Nicole Forsgren]]\"]\n---\n";
    let s = with(&[(REF, known), (NOTE, &kindle(""))]);
    let other = kindle("").replace("B07B9F83WM-1", "B-2").replace("Accelerate: The", "Beta: The");
    let (vault, text) = (s.vault.clone(), other.clone());
    s.answer(move |_| {
        vault.disk.put(NOTE, &text);
        Reply::status(404)
    });
    assert_eq!(complete(&s, NOTE, Mode::Automatic), Completed::Stale);
    assert_eq!((s.text(NOTE), s.text(REF)), (other, known.to_string()));
}

/// On a disk that ignores case, the note itself would be the reference its highlights go into, and then go
/// to the trash.
#[test]
fn a_note_asked_in_other_letters_is_not_a_duplicate_of_itself() {
    let s = with(&[(NOTE, &kindle("isbn: \"9781942788331\"\n"))]);
    s.answer(catalogue("9781942788331"));
    let note = done(complete(&s, "References/Kindle/accelerate.md", Mode::Asked));
    assert_eq!(note, "References/Kindle/forsgrenAccelerate2018.md");
    assert_eq!((s.paths(), s.vault.disk.trashed()), (vec![note], vec![]));
}

/// Automatic completion being off, as `BatchActions` runs over the references: the plan, then each note.
fn batch(s: &Setup, net: &dyn Http) -> (usize, Vec<Result<bool, LibraryError>>) {
    let complete = |note: &VaultPath| s.completer.complete_in_batch(note);
    let batch = BatchActions::new(&s.library, net).with_kindle(&complete);
    let plan = batch.plan(vec![path(NOTE)], &BatchAction::Complete);
    let done: Vec<_> = plan.todo().map(|note| run(batch.apply(note, &BatchAction::Complete))).collect();
    (plan.items.len() - done.len(), done)
}

fn off(files: &[(&str, &str)]) -> Setup {
    setup_with(files, Arc::new(FakePdf(None)), |s| s.complete_on_property_edit = false)
}

#[test]
fn completing_metadata_in_a_batch_finds_a_kindle_note_by_its_title() {
    let s = off(&[(NOTE, &kindle(""))]);
    s.answer(catalogue("9781942788331"));
    assert_eq!(batch(&s, &*s.net), (0, vec![Ok(true)]));
    let note = "References/Kindle/forsgrenAccelerate2018.md";
    assert_eq!((s.paths(), s.prop(note, "isbn")), (vec![note.to_string()], "9781942788331".into()));
}

#[test]
fn completing_metadata_in_a_batch_puts_the_highlights_in_the_reference_there_is() {
    let known =
        "---\ncitekey: forsgrenAccelerate2018\ntitle: Accelerate\nauthors: [\"[[Nicole Forsgren]]\"]\n---\nMine.\n";
    let s = off(&[(REF, known), (NOTE, &kindle(""))]);
    assert_eq!(batch(&s, &*s.net), (0, vec![Ok(true)]));
    let moved = "References/Kindle/forsgrenAccelerate2018.md";
    assert_eq!((s.paths(), s.vault.disk.trashed()), (vec![moved.to_string()], vec![NOTE.to_string()]));
    assert!(s.text(moved).contains("Mine.\n\n## Kindle highlights"));
}

#[test]
fn completing_metadata_in_a_batch_leaves_a_kindle_note_offline() {
    let s = off(&[(NOTE, &kindle(""))]);
    s.offline();
    let (skipped, done) = logic::lang::in_english(|| batch(&s, &*s.net));
    assert!(matches!(&done[..], [Err(why)] if why.to_string().contains("offline")), "{done:?}");
    assert_eq!((skipped, s.text(NOTE)), (0, kindle("")));
}
