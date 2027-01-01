use std::{future::poll_fn, sync::Mutex, task::Poll};

use futures::future::BoxFuture;
use library::traits::{Http, HttpError, Request, Response};

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: u64,
}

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

    pub fn json(body: &str) -> Reply {
        Reply::new(200, "application/json", body)
    }

    pub fn html(body: &str) -> Reply {
        Reply::new(200, "text/html; charset=utf-8", body)
    }

    pub fn bytes(content_type: &str, body: &[u8]) -> Reply {
        Reply::new(200, content_type, body)
    }

    pub fn status(status: u16) -> Reply {
        Reply::new(status, "text/plain", "")
    }

    pub fn error(why: HttpError) -> Reply {
        Reply { result: Err(why), delay_ms: 0 }
    }

    pub fn offline() -> Reply {
        Reply::error(HttpError::Offline("offline".to_string()))
    }

    pub fn never() -> Reply {
        Reply::error(HttpError::Timeout).after(u64::MAX)
    }

    pub fn header(mut self, name: &str, value: &str) -> Reply {
        if let Ok(response) = &mut self.result {
            response.headers.push((name.to_string(), value.to_string()));
        }
        self
    }

    pub fn after(mut self, ms: u64) -> Reply {
        self.delay_ms = ms;
        self
    }
}

type Handler = Box<dyn Fn(&Request) -> Reply + Send + Sync>;

pub struct FakeHttp {
    handler: Handler,
    calls: Mutex<Vec<Call>>,
}

impl FakeHttp {
    pub fn new(handler: impl Fn(&Request) -> Reply + Send + Sync + 'static) -> FakeHttp {
        FakeHttp { handler: Box::new(handler), calls: Mutex::default() }
    }

    pub fn routes(routes: Vec<(&'static str, Reply)>) -> FakeHttp {
        FakeHttp::new(move |req| {
            let known = routes.iter().find(|(part, _)| req.url.contains(part));
            known.map_or_else(|| Reply::status(404), |(_, reply)| reply.clone())
        })
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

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
