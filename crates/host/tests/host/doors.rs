//! The network, PDFium and the clock.

use std::time::{Duration, Instant};

use futures::future::join_all;
use host::{LocalClock, Pdfium, Web};
use library::{
    pdf::{PdfReadError, PdfReader},
    traits::{Clock, Http, HttpError, Request},
};

use super::*;
use server::{json, serve};

fn ask(url: String, timeout_ms: u64) -> Request {
    Request { url, headers: vec![("Accept".into(), "text/x".into())], timeout_ms }
}

#[test]
fn an_answer_comes_with_its_status_and_kind() {
    let server = serve(|path| if path == "there" { json("{}") } else { server::not_found() });
    let web = Web::new();
    let found = block_on(web.send(ask(format!("{}/there", server.address), 20_000))).unwrap();
    assert_eq!(
        (found.status, found.body, found.content_type.as_deref()),
        (200, b"{}".into(), Some("application/json"))
    );
    let missing = block_on(web.send(ask(format!("{}/other", server.address), 20_000))).unwrap();
    assert_eq!(missing.status, 404);
}

#[test]
fn a_silent_server_is_a_timeout_and_no_server_is_offline() {
    let server = serve(|_| None);
    let (web, start) = (Web::new(), Instant::now());
    let none = block_on(web.send(ask(server.address.clone(), 300)));
    assert_eq!(none.unwrap_err(), HttpError::Timeout);
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(block_on(web.send(ask(server.address.clone(), 0))).unwrap_err(), HttpError::Timeout);
    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let offline = block_on(web.send(ask(format!("http://{free}/"), 20_000)));
    assert!(matches!(offline, Err(HttpError::Offline(_))), "{offline:?}");
    assert!(matches!(block_on(web.send(ask("no address".into(), 20_000))), Err(HttpError::Other(_))));
}

#[test]
fn more_requests_than_threads_are_all_answered_and_a_dropped_one_harms_nobody() {
    let server = serve(|path| json(format!("\"{path}\"")));
    let web = Web::new();
    drop(web.send(ask(format!("{}/dropped", server.address), 20_000)));
    let all = join_all((0..30).map(|n| web.send(ask(format!("{}/{n}", server.address), 20_000))));
    for (n, answer) in block_on(all).into_iter().enumerate() {
        assert_eq!(answer.unwrap().body, format!("\"{n}\"").into_bytes());
    }
}

#[test]
fn pdfium_reads_the_front_and_the_annotations_and_says_what_it_cannot() {
    if !made::pdfium() {
        return;
    }
    let page = made::PageOf { text: vec![made::text(72., 700., "A quiet title")], annots: vec![] };
    let info: &[_] = &[("Title", "Quiet"), ("Author", "A. Writer")];
    let bytes = made::build_pdf(&[page.clone(), page], &made::Options { info, ..Default::default() });
    let front = Pdfium.opening(&bytes, 1).unwrap();
    assert_eq!((front.title.as_deref(), front.author.as_deref()), (Some("Quiet"), Some("A. Writer")));
    let words: String = front.pages[0].iter().map(|item| item.text.as_str()).collect();
    assert_eq!((front.pages.len(), words.trim()), (1, "A quiet title"));
    let read = Pdfium.annotations(&made::fixture("mimic-android-reader.pdf")).unwrap();
    assert!(read.pages.iter().any(|page| !page.annotations.is_empty()));
    assert_eq!(Pdfium.opening(&made::fixture("owner-password.pdf"), 1).map(drop), Ok(()));
    let bad = Pdfium.annotations(b"%PDF-1.7\nnot really").map(drop);
    assert!(matches!(&bad, Err(PdfReadError::Unreadable(_))), "{bad:?}");
}

#[test]
fn the_clock_is_the_computer_s() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert!(LocalClock.now_ms() >= now && LocalClock.now_ms() < now + 60_000);
    let (before, today, after) = (platform::clock::today(), LocalClock.today(), platform::clock::today());
    let today = (today.year, today.month as u32, today.day as u32);
    assert!(today == before || today == after);
}
