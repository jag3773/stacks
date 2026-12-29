//! When a file that keeps changing is due, and the automatic work of the app through a day of events: the
//! timer cases of `sync`, `vault` and `kindle` tests, with the time as a number.

use library::automatic::{Due, Event, Settling};

use super::*;

const DRAFT: &str = "References/Draft.md";
const WITH_DOI: &str = "---\ndoi: 10.1000/abc\n---\n";

fn due(path_: &str, tries: u32) -> Vec<Due> {
    vec![Due { path: path(path_), tries }]
}

/// What the app does when its timer rings: everything that is due.
fn ring(s: &Setup, queue: &mut Settling, now: u64) -> Vec<Outcome> {
    let mut done = Vec::new();
    for Due { path, .. } in queue.due(now) {
        let outcome = run(s.inbox.process(&path, Mode::Automatic)).unwrap();
        queue.finished(&path, now, outcome.is_worth_retrying());
        done.push(outcome);
    }
    done
}

#[test]
fn each_change_starts_the_wait_again() {
    let mut q = Settling::inbox();
    assert_eq!(q.next_due(), None);
    q.changed(&path("a"), 1000);
    q.changed(&path("a"), 1500);
    assert_eq!((q.due(2249), q.next_due()), (vec![], Some(2250)));
    assert_eq!(q.due(2250), due("a", 0));
    assert_eq!((q.due(9999), q.next_due()), (vec![], None), "it is being worked on");
    q.finished(&path("a"), 3000, false);
    assert_eq!((q.due(9999), q.len()), (vec![], 0));
}

#[test]
fn a_change_during_the_work_is_looked_at_once_the_work_settled() {
    let mut q = Settling::inbox();
    q.changed(&path("a"), 0);
    assert_eq!(q.due(750), due("a", 0));
    q.changed(&path("a"), 800);
    assert_eq!(q.due(5000), vec![], "never twice at once");
    q.finished(&path("a"), 5000, false);
    assert_eq!((q.due(5749), q.due(5750)), (vec![], due("a", 0)));
}

#[test]
fn a_retry_waits_longer_each_time_and_a_change_starts_afresh() {
    let mut q = Settling::inbox();
    q.changed(&path("a"), 0);
    let (mut now, mut waits) = (750, Vec::new());
    for tries in 0..7 {
        assert_eq!(q.due(now), due("a", tries));
        q.finished(&path("a"), now, true);
        let next = q.next_due().unwrap();
        waits.push((next - now) / 60_000);
        now = next;
    }
    assert_eq!(waits, [1, 2, 4, 8, 16, 32, 32]);
    q.changed(&path("a"), now);
    assert_eq!(q.due(now + 750), due("a", 0));
}

#[test]
fn a_file_that_is_gone_is_forgotten() {
    let mut q = Settling::inbox();
    q.changed(&path("a"), 0);
    q.forget(&path("a"));
    assert_eq!(q.due(9999), vec![]);
    q.changed(&path("b"), 0);
    q.due(750);
    q.forget(&path("b"));
    q.finished(&path("b"), 800, true);
    assert_eq!(q.len(), 0, "even when it left during the work");
}

#[test]
fn a_file_put_in_the_inbox_is_processed_after_it_settles() {
    let s = with(&[]);
    s.answer(page("<title>Alpha</title>"));
    let (mut q, clip) = (Settling::inbox(), path("Inbox/clip.md"));
    s.vault.disk.put(clip.as_str(), "---\nurl: https://example.com/a\n---\n");
    s.inbox.notice(&mut q, &clip, Event::Created, 0);
    s.inbox.notice(&mut q, &path("Notes/n.md"), Event::Created, 0);
    assert_eq!(ring(&s, &mut q, 749), []);
    assert_eq!(ring(&s, &mut q, 750), [Outcome::Filed(path("References/Alpha.md"))]);
    assert_eq!(q.len(), 0);
}

#[test]
fn a_pdf_that_arrives_slowly_is_filed_once_when_it_is_whole() {
    let s = with_pdfs(&[], "doi:10.1000/slow");
    s.answer(crossref("10.1000/slow", "Slow Copy"));
    let (mut q, slow) = (Settling::inbox(), path("Inbox/slow.pdf"));
    let arrives = |text: &str, event, now, q: &mut Settling| {
        s.vault.disk.put(slow.as_str(), text);
        s.inbox.notice(q, &slow, event, now);
    };
    arrives("%PDF-1.7\n1 0 obj", Event::Created, 0, &mut q);
    assert_eq!(ring(&s, &mut q, 1000), [Outcome::Incomplete]);
    arrives("%PDF-1.7\n1 0 obj\n<<>>", Event::Changed, 1000, &mut q);
    arrives(&pdf_file("whole"), Event::Changed, 1500, &mut q);
    assert_eq!(ring(&s, &mut q, 2000), [], "still settling");
    assert_eq!(ring(&s, &mut q, 2250).len(), 1);
    assert_eq!(s.references(), ["References/lovelaceSlowCopy1843.md"]);
    assert_eq!((q.len(), ring(&s, &mut q, 99_999)), (0, vec![]));
}

#[test]
fn editing_a_clip_that_waits_does_not_look_it_up_again() {
    let s = with(&[("Inbox/clip.md", "text")]);
    let (mut q, clip) = (Settling::inbox(), path("Inbox/clip.md"));
    s.inbox.notice(&mut q, &clip, Event::Changed, 0);
    assert_eq!(q.len(), 0);
    // But one the clipper is still writing is given its time.
    s.inbox.notice(&mut q, &clip, Event::Created, 0);
    s.inbox.notice(&mut q, &clip, Event::Changed, 700);
    assert_eq!(q.next_due(), Some(1450));
    s.inbox.notice(&mut q, &clip, Event::Removed, 800);
    assert_eq!(q.len(), 0);
}

#[test]
fn an_offline_file_is_tried_again_by_itself() {
    let s = with_pdfs(&[("Inbox/a.pdf", &pdf_file("a"))], "doi:10.1000/off");
    s.offline();
    let mut q = Settling::inbox();
    s.inbox.notice(&mut q, &path("Inbox/a.pdf"), Event::Created, 0);
    assert_eq!(ring(&s, &mut q, 750), [Outcome::Offline]);
    s.answer(crossref("10.1000/off", "Online Again"));
    assert_eq!(ring(&s, &mut q, 60_749), []);
    assert!(ring(&s, &mut q, 60_750)[0].note().is_some());
}

/// The wait for the network goes on: typing in the clip neither asks again nor starts the waits afresh.
#[test]
fn editing_a_clip_that_waits_for_the_network_does_not_look_it_up_again() {
    let s = with(&[("Inbox/clip.md", "---\nurl: https://a.example\n---\n")]);
    s.offline();
    let (mut q, clip) = (Settling::inbox(), path("Inbox/clip.md"));
    s.inbox.notice(&mut q, &clip, Event::Created, 0);
    assert_eq!(ring(&s, &mut q, 750), [Outcome::Offline]);
    s.inbox.notice(&mut q, &clip, Event::Changed, 1000);
    assert_eq!(q.next_due(), Some(60_750));
}

#[test]
fn files_already_there_are_processed_shortly_after_the_start() {
    let clip = [("Inbox/while-closed.md", "---\nurl: https://example.com/closed\n---\n")];
    let s = with(&clip);
    s.answer(page("<title>While Closed</title>"));
    let mut q = Settling::inbox();
    s.inbox.at_start(&mut q, 0).unwrap();
    assert_eq!(ring(&s, &mut q, 4999), [], "a sync brings its files in first");
    assert_eq!(ring(&s, &mut q, 5000), [Outcome::Filed(path("References/Closed.md"))]);

    let off: [fn(&mut Settings); 2] = [|s| s.process_inbox_automatically = false, |s| s.app.automations = false];
    for change in off {
        let s = setup_with(&clip, Arc::new(FakePdf(None)), change);
        let mut q = Settling::inbox();
        s.inbox.at_start(&mut q, 0).unwrap();
        s.inbox.notice(&mut q, &path(clip[0].0), Event::Created, 0);
        assert_eq!(q.len(), 0);
        assert_eq!(s.automatic(clip[0].0), Outcome::NotWaiting, "switched off while it settled");
        assert!(s.urls().is_empty());
        assert!(s.process(clip[0].0, Mode::Asked).is_ok_and(|done| done.note().is_some()), "the command still works");
    }
}

#[test]
fn a_draft_is_due_two_seconds_after_its_last_edit() {
    let s = with(&[(DRAFT, WITH_DOI)]);
    let (mut q, draft) = (Settling::notes(), path(DRAFT));
    s.completer.notice(&mut q, &draft, Event::Changed, 0);
    s.completer.notice(&mut q, &draft, Event::Changed, 1000);
    assert_eq!((q.due(2999), q.due(3000)), (vec![], due(DRAFT, 0)));
}

#[test]
fn a_draft_that_no_longer_needs_completing_is_forgotten() {
    let s = with(&[(DRAFT, WITH_DOI)]);
    let (mut q, draft) = (Settling::notes(), path(DRAFT));
    s.completer.notice(&mut q, &draft, Event::Changed, 0);
    s.vault.disk.put(DRAFT, "---\ndoi: 10.1000/abc\ncitekey: manual\n---\n");
    s.completer.notice(&mut q, &draft, Event::Changed, 500);
    assert_eq!(q.len(), 0, "not only skipped");
    s.vault.disk.put(DRAFT, WITH_DOI);
    s.completer.notice(&mut q, &draft, Event::Changed, 1000);
    s.completer.notice(&mut q, &draft, Event::Removed, 1500);
    assert_eq!(q.len(), 0, "moved elsewhere");
}

#[test]
fn a_note_moved_into_the_library_is_completed_once_it_settles() {
    let kindle = "---\nkindle-bookId: B1\nkindle-title: Alpha Book\nkindle-author: Ann Author\n---\n";
    let s = with(&[("Resources/a.md", kindle)]);
    let mut q = Settling::notes();
    s.completer.notice(&mut q, &path("Resources/a.md"), Event::Created, 0);
    assert_eq!(q.len(), 0, "outside the library, nothing happens");
    s.vault.disk.remove("Resources/a.md");
    s.vault.disk.put("References/Kindle/a.md", kindle);
    let moved = path("References/Kindle/a.md");
    s.completer.notice(&mut q, &path("Resources/a.md"), Event::Removed, 10);
    s.completer.notice(&mut q, &moved, Event::Created, 10);
    assert_eq!(q.due(2010), due("References/Kindle/a.md", 0));
    let done = run(s.completer.complete(&moved, Mode::Automatic)).unwrap();
    q.finished(&moved, 2020, done.is_worth_retrying());
    // The library's own rename comes back as an event, and asks for nothing.
    let named = path("References/Kindle/authorAlphaBook.md");
    assert!(s.has(named.as_str()));
    s.completer.notice(&mut q, &named, Event::Created, 2100);
    assert_eq!(q.len(), 0);
}
