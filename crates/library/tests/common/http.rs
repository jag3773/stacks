//! A network that answers what the test says, and remembers what was asked.

use std::{future::poll_fn, sync::Mutex, task::Poll};

use futures::future::BoxFuture;
use library::traits::{Http, HttpError, Request, Response};

/// A request that was sent.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: u64,
}

/// What the network answers to one request, and when.
#[derive(Clone, Debug)]
pub struct Reply {
    result: Result<Response, HttpError>,
    delay_ms: u64,
}

impl Reply {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Reply {
        let content_type = content_type.to_string();
        let headers = vec![("content-type".to_string(), content_type.clone())];
        let response = Response { status, body: body.into(), content_type: Some(content_type), headers };
        Reply { result: Ok(response), delay_ms: 0 }
    }

    /// 200, with JSON.
    pub fn json(body: &str) -> Reply {
        Reply::new(200, "application/json", body)
    }

    /// 200, with a web page.
    pub fn html(body: &str) -> Reply {
        Reply::new(200, "text/html; charset=utf-8", body)
    }

    /// 200, with bytes such as a PDF's.
    pub fn bytes(content_type: &str, body: &[u8]) -> Reply {
        Reply::new(200, content_type, body)
    }

    /// A status and nothing else: 404, 500, 429.
    pub fn status(status: u16) -> Reply {
        Reply::new(status, "text/plain", "")
    }

    /// No response at all: the computer is offline, the connection dropped.
    pub fn error(why: HttpError) -> Reply {
        Reply { result: Err(why), delay_ms: 0 }
    }

    pub fn offline() -> Reply {
        Reply::error(HttpError::Offline("offline".to_string()))
    }

    /// Never answers: the request ends at its timeout.
    pub fn never() -> Reply {
        Reply::error(HttpError::Timeout).after(u64::MAX)
    }

    /// The same answer with one more header.
    pub fn header(mut self, name: &str, value: &str) -> Reply {
        if let Ok(response) = &mut self.result {
            response.headers.push((name.to_string(), value.to_string()));
        }
        self
    }

    /// The same answer, `ms` later. Time is not spent: each turn of the executor counts for one
    /// millisecond, so of several requests sent together the shortest delay ends first. A delay longer
    /// than the request's timeout gives `HttpError::Timeout`.
    pub fn after(mut self, ms: u64) -> Reply {
        self.delay_ms = ms;
        self
    }
}

type Handler = Box<dyn Fn(&Request) -> Reply + Send + Sync>;

/// A network made of one function from a request to its answer.
pub struct FakeHttp {
    handler: Handler,
    calls: Mutex<Vec<Call>>,
}

impl FakeHttp {
    pub fn new(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> FakeHttp {
        FakeHttp { handler: Box::new(handler), calls: Mutex::default() }
    }

    /// Answers by the first route whose text is in the address, and 404 to any other.
    pub fn routes(routes: Vec<(&'static str, Reply)>) -> FakeHttp {
        FakeHttp::new(move |req| {
            let known = routes.iter().find(|(part, _)| req.url.contains(part));
            known.map_or_else(|| Reply::status(404), |(_, reply)| reply.clone())
        })
    }

    /// Every request sent, in order.
    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    /// The addresses asked, in order.
    pub fn urls(&self) -> Vec<String> {
        self.calls().into_iter().map(|call| call.url).collect()
    }
}

impl Http for FakeHttp {
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>> {
        let Reply { result, delay_ms } = (self.handler)(&req);
        let Request { url, headers, timeout_ms } = req;
        self.calls.lock().unwrap().push(Call { url, headers, timeout_ms });
        Box::pin(async move {
            let mut left = delay_ms.min(timeout_ms);
            poll_fn(|cx| {
                if left == 0 {
                    return Poll::Ready(());
                }
                left -= 1;
                cx.waker().wake_by_ref();
                Poll::Pending
            })
            .await;
            if delay_ms > timeout_ms { Err(HttpError::Timeout) } else { result }
        })
    }
}
