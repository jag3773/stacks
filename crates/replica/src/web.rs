//! The bucket's HTTPS, each request on a thread of its own: the engine awaits the answer, and may do other things.

use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use platform::transfer::{self, Client, Exchange, Failure, Policy};
use sync::{
    BucketError,
    bucket::http::{Http, Method, Request, Response},
};

/// Requests at once. The others wait for a place, and their own time begins when they have it.
const AT_ONCE: usize = 6;

/// The network, as the user's policy lets it be used. Its clones share their connections and their places.
#[derive(Clone)]
pub struct Web {
    client: Client,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    now: Mutex<Now>,
    freed: Condvar,
}

#[derive(Default)]
struct Now {
    /// Requests that are out.
    out: usize,
    exchange: Option<Exchange>,
}

/// One of the places, given back when dropped.
struct Place<'a>(&'a Shared);

impl Shared {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for a place. One comes: no request is out for longer than its timeout.
    fn take(&self) -> Place<'_> {
        let waited = self.freed.wait_while(self.now(), |now| now.out >= AT_ONCE);
        waited.unwrap_or_else(PoisonError::into_inner).out += 1;
        Place(self)
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        self.0.now().out -= 1;
        self.0.freed.notify_one();
    }
}

impl Web {
    /// Fails if this computer has no list of certificates.
    pub fn new(policy: Policy) -> Result<Web, BucketError> {
        Ok(Web { client: Client::new(policy).map_err(failed)?, shared: Arc::default() })
    }

    /// How the connection of the last answer agreed on its key. `None` before the first one, after a server was refused,
    /// and for a server on this computer without TLS.
    pub fn exchange(&self) -> Option<Exchange> {
        self.shared.now().exchange
    }
}

impl Http for Web {
    // ponytail: a request that waits holds a thread, and its body. The engine sends a few at a time.
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, BucketError>> {
        let (answer, answered) = oneshot::channel();
        let Web { client, shared } = self.clone();
        let started = thread::Builder::new().spawn(move || {
            let place = shared.take();
            // Nobody waits for the answer any more.
            if answer.is_canceled() {
                return;
            }
            let done = client.send(asked(request));
            shared.now().exchange = done.as_ref().ok().and_then(|answer| answer.exchange);
            drop(place);
            answer.send(done.map(answered_with).map_err(failed)).ok();
        });
        async move {
            started.map_err(|e| BucketError::Other(e.to_string()))?;
            answered.await.unwrap_or_else(|_| Err(BucketError::Other("the network thread stopped".into())))
        }
        .boxed()
    }
}

fn asked(request: Request) -> transfer::Request {
    let Request { method, url, headers, body, timeout_ms, max } = request;
    let method = match method {
        Method::Get => transfer::Method::Get,
        Method::Put => transfer::Method::Put,
        Method::Delete => transfer::Method::Delete,
    };
    transfer::Request { method, url, headers, body, timeout: Duration::from_millis(timeout_ms), max }
}

fn answered_with(answer: transfer::Response) -> Response {
    Response { status: answer.status, headers: answer.headers, body: answer.body }
}

fn failed(failure: Failure) -> BucketError {
    match failure {
        Failure::Offline(why) => BucketError::Offline(why),
        Failure::Timeout => BucketError::Timeout,
        Failure::TooLarge => BucketError::TooLarge,
        Failure::Classical => BucketError::Classical,
        Failure::Other(why) => BucketError::Other(why),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
        time::Instant,
    };

    use futures::{executor::block_on, future::join_all};

    use super::*;

    /// A server on this computer that answers with what it was sent, after `pause`. Counts the most it had at once.
    fn serve(pause: Duration) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let seen = most.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (now, most) = (now.clone(), most.clone());
                thread::spawn(move || {
                    let mut stream = BufReader::new(stream.unwrap());
                    loop {
                        let mut head = String::new();
                        while !head.ends_with("\r\n\r\n") {
                            if stream.read_line(&mut head).unwrap_or(0) == 0 {
                                return;
                            }
                        }
                        let length =
                            head.to_lowercase().lines().find_map(|l| l.strip_prefix("content-length: ")?.parse().ok());
                        let mut body = vec![0; length.unwrap_or(0)];
                        stream.read_exact(&mut body).unwrap();
                        most.fetch_max(now.fetch_add(1, SeqCst) + 1, SeqCst);
                        thread::sleep(pause);
                        now.fetch_sub(1, SeqCst);
                        let body = [head.as_bytes(), &body].concat();
                        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nETag: x\r\n\r\n", body.len());
                        if stream.get_mut().write_all(&[head.as_bytes(), &body].concat()).is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (address, seen)
    }

    fn request(method: Method, url: &str, body: &[u8]) -> Request {
        let headers = vec![("if-none-match".into(), "*".into())];
        Request { method, url: url.into(), headers, body: body.to_vec(), timeout_ms: 20_000, max: 1000 }
    }

    #[test]
    fn a_request_goes_out_as_it_is_and_its_answer_comes_back() {
        let (address, _) = serve(Duration::ZERO);
        let web = Web::new(Policy::PostQuantum).unwrap();
        for (method, body) in [(Method::Put, "sealed"), (Method::Get, ""), (Method::Delete, "")] {
            let answer = block_on(web.send(request(method, &format!("{address}/a?b=c"), body.as_bytes()))).unwrap();
            let sent = String::from_utf8(answer.body.clone()).unwrap();
            assert!(sent.starts_with(&format!("{} /a?b=c HTTP/1.1\r\n", method.name())), "{sent}");
            assert!(sent.to_lowercase().contains("if-none-match: *\r\n") && sent.ends_with(body), "{sent}");
            assert_eq!((answer.status, answer.header("etag")), (200, Some("x")));
        }
        assert_eq!(web.exchange(), None, "no TLS here");
        let large = block_on(web.send(request(Method::Put, &address, &[b'a'; 1000])));
        assert_eq!(large, Err(BucketError::TooLarge));
    }

    /// Sixty at once, of 300 ms each, in six places: the last wait longer than their own timeout, and are not late. That
    /// timeout is far more than one takes: a busy computer stalls for a good part of a second.
    #[test]
    fn six_go_at_once_and_waiting_for_a_place_is_not_counted() {
        let (address, most) = serve(Duration::from_millis(300));
        let web = Web::new(Policy::PostQuantum).unwrap();
        // Dropped before it is answered: its place comes back.
        drop(web.send(request(Method::Get, &address, b"")));
        let timed = Request { timeout_ms: 2_000, ..request(Method::Get, &address, b"") };
        let start = Instant::now();
        let answers = block_on(join_all((0..60).map(|_| web.send(timed.clone()))));
        assert!(start.elapsed() > Duration::from_millis(2_500), "some waited longer than their timeout");
        // A third of them would be, if the wait counted.
        let late = answers.iter().filter(|answer| answer.is_err()).count();
        assert!(late <= 4, "{late} were late");
        assert!((2..=AT_ONCE).contains(&most.load(SeqCst)), "{most:?}");
    }

    #[test]
    fn a_server_that_is_not_there_is_offline_and_a_silent_one_is_late() {
        let web = Web::new(Policy::PostQuantum).unwrap();
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let answer = block_on(web.send(request(Method::Get, &format!("http://{free}"), b"")));
        assert!(matches!(answer, Err(BucketError::Offline(_))), "{answer:?}");
        let silent = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", silent.local_addr().unwrap());
        let answer = block_on(web.send(Request { timeout_ms: 200, ..request(Method::Get, &url, b"") }));
        assert_eq!(answer, Err(BucketError::Timeout));
    }
}
