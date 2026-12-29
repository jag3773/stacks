//! Keeping the inbox safe offline and while files are still arriving: the plugin's `sync.ts`. The inbox
//! cases of its `sync.test.ts` are ported with the inbox.

mod common;

use common::*;
use library::{
    network::{NetworkTracker, looks_complete},
    traits::{Http, HttpError, Request},
};

/// What a tracker says after these answers: unreachable, incomplete.
fn after(replies: Vec<Reply>) -> (bool, bool) {
    let next = std::sync::Mutex::new(replies.clone().into_iter());
    let http = FakeHttp::new(move |_| next.lock().unwrap().next().unwrap());
    let tracker = NetworkTracker::new(&http);
    for _ in replies {
        let _ = run(tracker.send(Request { url: "https://a.example".into(), headers: vec![], timeout_ms: 5 }));
    }
    (tracker.unreachable(), tracker.incomplete())
}

#[test]
fn the_network_is_unreachable_when_nothing_answered() {
    assert_eq!(after(vec![]), (false, false), "nothing was asked");
    assert_eq!(after(vec![Reply::offline(), Reply::never()]), (true, true));
    assert_eq!(after(vec![Reply::offline(), Reply::status(404)]), (false, true));
}

#[test]
fn not_found_is_trusted_only_when_every_service_answered() {
    assert_eq!(after(vec![Reply::json("{}"), Reply::status(404), Reply::status(403)]), (false, false));
    assert_eq!(after(vec![Reply::status(429)]), (false, true));
    assert_eq!(after(vec![Reply::json("{}"), Reply::status(503)]), (false, true));
}

#[test]
fn a_tracker_hands_over_what_it_gets() {
    let http = FakeHttp::routes(vec![("a", Reply::json("1")), ("b", Reply::error(HttpError::Other("x".into())))]);
    let tracker = NetworkTracker::new(&http);
    let ask = |url: &str| run(tracker.send(Request { url: url.into(), headers: vec![], timeout_ms: 5 }));
    assert_eq!(ask("a").unwrap().body, b"1");
    assert_eq!(ask("b").unwrap_err(), HttpError::Other("x".into()));
}

#[test]
fn a_whole_pdf_ends_with_startxref_and_eof() {
    let start = "%PDF-1.7\n1 0 obj\n<<>>\nendobj\ntrailer\n<<>>\n";
    let is_whole = |end: &str| looks_complete(format!("{start}{end}").as_bytes());
    assert!(is_whole("startxref\n9\n%%EOF\n"));
    assert!(is_whole("startxref\r\n9\r\n%%EOF"), "CR LF line ends");
    assert!(is_whole(&format!("startxref\n9\n%%EOF\n{}", " ".repeat(500))), "spaces after the end");
    assert!(!is_whole("trai"), "cut before the end");
    assert!(!is_whole(&format!("startxref\n0\n%%EOF\n{}", "x".repeat(2000))));
    assert!(!is_whole("startxref\n9\n%%EOF\nmore"));
    assert!(!is_whole("startxref9\n%%EOF") && !is_whole("startxref\n%%EOF") && !is_whole("startxref\n9%%EOF"));
    assert!(!is_whole("9\n%%EOF"));
    assert!(!looks_complete(b"") && !looks_complete(b"%%EOF") && !looks_complete(b" "));
}

#[test]
fn the_text_of_an_end_inside_a_cut_pdf_does_not_count() {
    let whole = b"%PDF-1.7\n1 0 obj\nstream\n(The marker %%EOF ends a file.) Tj\nendstream\nstartxref\n9\n%%EOF\n";
    assert!(looks_complete(whole));
    let at = whole.windows(5).position(|w| w == b"%%EOF").unwrap();
    assert!(!looks_complete(&whole[..at + 5]) && !looks_complete(&whole[..at + 40]));
}
