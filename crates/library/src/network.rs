use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use futures::future::{BoxFuture, FutureExt};

use crate::traits::{Http, HttpError, Request, Response};

pub struct NetworkTracker<'a> {
    http: &'a dyn Http,
    answers: AtomicUsize,
    failures: AtomicUsize,
    transient: AtomicUsize,
}

impl<'a> NetworkTracker<'a> {
    pub fn new(http: &'a dyn Http) -> NetworkTracker<'a> {
        NetworkTracker { http, answers: 0.into(), failures: 0.into(), transient: 0.into() }
    }

    pub fn unreachable(&self) -> bool {
        self.failures.load(Relaxed) > 0 && self.answers.load(Relaxed) == 0
    }

    pub fn incomplete(&self) -> bool {
        self.failures.load(Relaxed) > 0 || self.transient.load(Relaxed) > 0
    }
}

impl Http for NetworkTracker<'_> {
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        async move {
            let result = self.http.send(req).await;
            match &result {
                Ok(res) => {
                    self.answers.fetch_add(1, Relaxed);
                    if res.status == 429 || res.status >= 500 {
                        self.transient.fetch_add(1, Relaxed);
                    }
                }
                Err(_) => _ = self.failures.fetch_add(1, Relaxed),
            }
            result
        }
        .boxed()
    }
}

pub fn looks_complete(bytes: &[u8]) -> bool {
    let is_space = |b: &u8| b"\0\t\n\x0c\r ".contains(b);
    let before = |s: &'_ [u8], is_in: &dyn Fn(&u8) -> bool| {
        let end = s.iter().rposition(|b| !is_in(b)).map_or(0, |i| i + 1);
        (end < s.len()).then_some(end)
    };
    let tail = &bytes[bytes.len().saturating_sub(1024)..];
    let check = || {
        let s = &tail[..before(tail, &is_space).unwrap_or(tail.len())];
        let s = s.strip_suffix(b"%%EOF")?;
        let s = &s[..before(s, &is_space)?];
        let s = &s[..before(s, &u8::is_ascii_digit)?];
        let s = &s[..before(s, &is_space)?];
        s.strip_suffix(b"startxref")
    };
    check().is_some()
}
