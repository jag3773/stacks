//! One request on the wire, and what its errors mean.

use std::{
    io::{self, Read},
    time::{Duration, Instant},
};

use logic::lang::tr;
use ureq::{
    Agent, Error,
    http::{Request as Head, header::HeaderValue},
};

use super::{Failure, Method, Request, Response, tls};
use crate::http::{self, is_loopback};

/// Why one request has no answer.
pub(super) enum Failed {
    Net(Error),
    Given(Failure),
}

impl From<Error> for Failed {
    fn from(e: Error) -> Failed {
        Failed::Net(e)
    }
}

/// One request and its answer, by `end`. `alive` is called for each part of the answer.
pub(super) fn run(agent: &Agent, request: &Request, end: Instant, alive: &dyn Fn()) -> Result<Response, Failed> {
    let left = || {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { Err(Failed::Given(Failure::Timeout)) } else { Ok(left) }
    };
    let method = match request.method {
        Method::Get => "GET",
        Method::Put => "PUT",
        Method::Delete => "DELETE",
    };
    let head = Head::builder().method(method).uri(&request.url);
    let head = request.headers.iter().fold(head, |head, (name, value)| head.header(name, value));
    let bad = |_| {
        Failed::Given(Failure::Other(tr("an address or header is not valid", "adresse ou en-tête non valide").into()))
    };
    let left_now = left()?;
    let answer = match request.method {
        Method::Put => agent.run(ready(agent, head.body(&request.body[..]).map_err(bad)?, left_now, &request.url))?,
        _ => agent.run(ready(agent, head.body(()).map_err(bad)?, left_now, &request.url))?,
    };
    let text = |value: &HeaderValue| String::from_utf8_lossy(value.as_bytes()).into_owned();
    let status = answer.status().as_u16();
    let headers = answer.headers().iter().map(|(name, value)| (name.to_string(), text(value))).collect();
    let mut body = Vec::new();
    let mut reader = answer.into_body().into_reader().take(request.max.saturating_add(1));
    let mut piece = vec![0; 1 << 16];
    loop {
        match reader.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => {
                body.extend_from_slice(&piece[..n]);
                alive();
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::from(e).into()),
        }
        left()?;
    }
    if body.len() as u64 > request.max {
        return Err(Failed::Given(Failure::TooLarge));
    }
    Ok(Response { status, headers, body, exchange: tls::exchange() })
}

/// The request with its time, and without a proxy for this computer's own servers.
fn ready<B: ureq::AsSendBody>(agent: &Agent, head: Head<B>, timeout: Duration, url: &str) -> Head<B> {
    let config = agent.configure_request(head).timeout_global(Some(timeout));
    if is_loopback(url) { config.proxy(None).build() } else { config.build() }
}

/// What an error of the client is for the caller.
pub(super) fn explain(e: Error) -> Failure {
    use io::ErrorKind::*;
    if let Error::Io(cut) = &e
        && matches!(cut.kind(), UnexpectedEof | ConnectionReset | ConnectionAborted | BrokenPipe)
    {
        return Failure::Offline(e.to_string());
    }
    match e {
        // It repeats the address.
        Error::BadUri(_) => Failure::Other(tr("an address is not valid", "une adresse n'est pas valide").into()),
        e => match http::Failure::from(e) {
            http::Failure::Offline(why) => Failure::Offline(why),
            http::Failure::Timeout => Failure::Timeout,
            http::Failure::TooLarge => Failure::TooLarge,
            http::Failure::Other(why) => Failure::Other(why),
        },
    }
}
