//! The one request an S3 bucket needs from the network. A computer sends it with its own HTTPS client, a phone with its
//! own too, and tests answer from recorded files.

use std::{fmt, sync::Arc};

use futures::future::BoxFuture;

use crate::error::BucketError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
    Delete,
}

impl Method {
    /// As HTTP writes it.
    pub fn name(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

/// A request, whole: nothing is to be added to it but what HTTP itself needs (`Host`, `Content-Length`, even for an
/// empty body).
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    /// Signed: who has it can do this one thing until it expires. It stays out of logs and messages.
    pub url: String,
    /// The names are in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// For the whole exchange, from the connection to the last byte.
    pub timeout_ms: u64,
    /// The longest body to take: beyond it, the answer is `BucketError::TooLarge`, and the rest is not read.
    pub max: u64,
}

impl fmt::Debug for Request {
    /// Without the signature, nor the content.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = self.url.split('?').next().unwrap_or_default();
        write!(f, "{} {place} ({} bytes)", self.method.name(), self.body.len())
    }
}

/// What the server said, whatever its status.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// The names may be in any case.
    pub headers: Vec<(String, String)>,
    /// The bytes as they came, all of them: a body cut short is an error, not an answer.
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// Sends one request and brings back one answer. A status such as 404 or 503 is an answer, not an error. It does not
/// follow redirections (the signature is good for one address only) and does not try again: `retry` does, and knows
/// what a second try means.
pub trait Http: Send + Sync {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, BucketError>>;
}

impl<T: Http + ?Sized> Http for Arc<T> {
    fn send(&self, request: Request) -> BoxFuture<'_, Result<Response, BucketError>> {
        (**self).send(request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_shown_without_its_signature() {
        let request = Request {
            method: Method::Put,
            url: "https://bucket.example/stacks/log/1?X-Amz-Credential=me&X-Amz-Signature=secret".into(),
            headers: Vec::new(),
            body: b"sealed".to_vec(),
            timeout_ms: 1,
            max: 1,
        };
        assert_eq!(format!("{request:?}"), "PUT https://bucket.example/stacks/log/1 (6 bytes)");
    }

    #[test]
    fn a_header_is_found_whatever_its_case() {
        let response = Response { headers: vec![("Content-Range".into(), "x".into())], ..Response::default() };
        assert_eq!((response.header("content-range"), response.header("etag")), (Some("x"), None));
    }
}
