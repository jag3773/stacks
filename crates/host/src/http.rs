//! Web requests on a few threads: the client waits for each answer, and the library must not.

use std::{
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread,
    time::{Duration, Instant},
};

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use library::traits::{Http, HttpError, Request, Response};
use platform::http::{Failure, get};

/// Requests at once, for all hosts together: the library asks one or two things at a time, and no service sees
/// more than this from one user.
const THREADS: usize = 4;
/// A PDF larger than this is no paper.
const LARGEST: u64 = 200 << 20;

struct Job {
    request: Request,
    end: Instant,
    answer: oneshot::Sender<Result<Response, HttpError>>,
}

/// The network. Its threads end with it.
pub struct Web(mpsc::Sender<Job>);

impl Web {
    pub fn new() -> Web {
        let (jobs, waiting) = mpsc::channel();
        let waiting = Arc::new(Mutex::new(waiting));
        for _ in 0..THREADS {
            let waiting = waiting.clone();
            thread::spawn(move || {
                loop {
                    let next = waiting.lock().unwrap_or_else(PoisonError::into_inner).recv();
                    let Ok(job) = next else { return };
                    carry_out(job);
                }
            });
        }
        Web(jobs)
    }
}

impl Default for Web {
    fn default() -> Web {
        Web::new()
    }
}

impl Http for Web {
    // ponytail: the time spent waiting for a thread counts, but a request that never gets one is only told when
    // one is free, at the end of another's timeout. It takes five requests at once.
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let (answer, answered) = oneshot::channel();
        // A timeout without end would overflow the clock.
        let timeout = Duration::from_millis(request.timeout_ms.min(3_600_000));
        let asked = self.0.send(Job { request, end: Instant::now() + timeout, answer });
        async move {
            let gone = || HttpError::Other("the network threads have stopped".into());
            asked.map_err(|_| gone())?;
            answered.await.unwrap_or_else(|_| Err(gone()))
        }
        .boxed()
    }
}

fn carry_out(job: Job) {
    // Nobody waits for the answer any more.
    if job.answer.is_canceled() {
        return;
    }
    let left = job.end.saturating_duration_since(Instant::now());
    let answer = if left.is_zero() { Err(HttpError::Timeout) } else { ask(&job.request, left) };
    job.answer.send(answer).ok();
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
