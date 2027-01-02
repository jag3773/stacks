use std::{
    sync::{Arc, Condvar, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use library::traits::{Http, HttpError, Request, Response};
use platform::http::{Failure, get};

const AT_ONCE: usize = 4;
const LARGEST: u64 = 200 << 20;

#[derive(Default)]
pub struct Web(Arc<Places>);

#[derive(Default)]
struct Places {
    taken: Mutex<usize>,
    freed: Condvar,
}

struct Place<'a>(&'a Places);

impl Places {
    fn take(&self, end: Instant) -> Option<Place<'_>> {
        let taken = self.taken.lock().unwrap_or_else(PoisonError::into_inner);
        let left = end.saturating_duration_since(Instant::now());
        let waited = self.freed.wait_timeout_while(taken, left, |taken| *taken >= AT_ONCE);
        let (mut taken, _) = waited.unwrap_or_else(PoisonError::into_inner);
        if *taken >= AT_ONCE {
            return None;
        }
        *taken += 1;
        Some(Place(self))
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.taken.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        self.0.freed.notify_one();
    }
}

impl Web {
    pub fn new() -> Web {
        Web::default()
    }
}

impl Http for Web {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let (answer, answered) = oneshot::channel();
        let end = Instant::now() + Duration::from_millis(request.timeout_ms.min(3_600_000));
        let places = self.0.clone();
        let started = thread::Builder::new().spawn(move || {
            let place = places.take(end);
            if answer.is_canceled() {
                return;
            }
            let left = end.saturating_duration_since(Instant::now());
            let done = if place.is_none() || left.is_zero() { Err(HttpError::Timeout) } else { ask(&request, left) };
            answer.send(done).ok();
        });
        async move {
            started.map_err(|e| HttpError::Other(e.to_string()))?;
            answered.await.unwrap_or_else(|_| Err(HttpError::Other("the network thread stopped".into())))
        }
        .boxed()
    }
}

fn ask(request: &Request, timeout: Duration) -> Result<Response, HttpError> {
    let answer = get(&request.url, &request.headers, timeout, LARGEST).map_err(|e| match e {
        Failure::Timeout => HttpError::Timeout,
        Failure::Offline(why) => HttpError::Offline(why),
        Failure::TooLarge | Failure::Other(_) => HttpError::Other(e.to_string()),
    })?;
    let kind = answer.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("content-type"));
    let content_type = kind.map(|(_, value)| value.clone());
    Ok(Response { status: answer.status, body: answer.body, content_type, headers: answer.headers })
}
