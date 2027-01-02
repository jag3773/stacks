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
    pub fn name(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Put => "PUT",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout_ms: u64,
    pub max: u64,
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let place = self.url.split('?').next().unwrap_or_default();
        write!(f, "{} {place} ({} bytes)", self.method.name(), self.body.len())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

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
