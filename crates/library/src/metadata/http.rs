//! Asking a service on the network: one request, its answer read as text or JSON, and why it failed.

mod charset;
mod json;

use std::fmt;

pub use charset::decode_text;
pub use json::parse_json;
use logic::lang::tr;
use serde_json::Value;

use crate::{
    js::{push_escaped, trim},
    traits::{Http, HttpError, Request, Response},
};

/// How long one request may take.
pub const TIMEOUT_MS: u64 = 15_000;

/// The longest JSON answer that is read. Real records are a thousand times smaller.
const MAX_JSON: usize = 8 << 20;

/// Why a service gave nothing. That it does not know the source is not an error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceError {
    /// No answer came.
    Http(HttpError),
    /// It answered with this status.
    Status(u16),
    /// Its answer is not in the format it promises: a sign-in page, a text cut short.
    Malformed,
    /// Its answer is too long to be a record.
    TooLarge,
    /// A robot check or a sign-in wall stands in place of the page.
    Blocked,
}

impl fmt::Display for SourceError {
    /// For the user, in the interface's language.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SourceError::Http(HttpError::Timeout) => f.write_str(tr("no answer in time", "pas de réponse à temps")),
            SourceError::Http(HttpError::Offline(why)) => {
                write!(f, "{} ({why})", tr("it can't be reached", "injoignable"))
            }
            SourceError::Http(HttpError::Other(why)) => f.write_str(why),
            SourceError::Status(status) => {
                write!(f, "{} {status}", tr("the server answered", "le serveur a répondu"))
            }
            SourceError::Malformed => f.write_str(tr("its answer can't be read", "réponse illisible")),
            SourceError::TooLarge => f.write_str(tr("its answer is too long", "réponse trop longue")),
            SourceError::Blocked => f.write_str(tr(
                "it asks for a robot check or a sign-in",
                "vérification anti-robot ou connexion demandée",
            )),
        }
    }
}

impl std::error::Error for SourceError {}

impl From<HttpError> for SourceError {
    fn from(why: HttpError) -> Self {
        SourceError::Http(why)
    }
}

/// A header of a response, whatever the case of its name.
pub fn header<'a>(res: &'a Response, name: &str) -> Option<&'a str> {
    let sent = res.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str());
    sent.or_else(|| res.content_type.as_deref().filter(|_| name.eq_ignore_ascii_case("content-type")))
}

pub fn is_success(status: u16) -> bool {
    (200..300).contains(&status)
}

/// One request, whatever the status of its answer.
pub(crate) async fn send(http: &dyn Http, url: &str, accept: &str) -> Result<Response, HttpError> {
    let headers = vec![("Accept".to_string(), accept.to_string())];
    http.send(Request { url: url.to_string(), headers, timeout_ms: TIMEOUT_MS }).await
}

/// A successful answer; `None` when the service says it has nothing under this address.
pub(crate) async fn get(http: &dyn Http, url: &str, accept: &str) -> Result<Option<Response>, SourceError> {
    let res = send(http, url, accept).await?;
    match res.status {
        200..300 => Ok(Some(res)),
        404 | 410 => Ok(None),
        status => Err(SourceError::Status(status)),
    }
}

/// `get`, for a JSON record.
pub(crate) async fn get_json(http: &dyn Http, url: &str, accept: &str) -> Result<Option<Value>, SourceError> {
    let Some(res) = get(http, url, accept).await? else { return Ok(None) };
    if res.body.len() > MAX_JSON {
        return Err(SourceError::TooLarge);
    }
    parse_json(&decode_text(&res.body, header(&res, "content-type"))).map(Some).ok_or(SourceError::Malformed)
}

/// The text of a field, trimmed; `None` when it is empty or not a text.
pub(crate) fn field<'a>(record: &'a Value, key: &str) -> Option<&'a str> {
    text(record.get(key)?)
}

pub(crate) fn text(v: &Value) -> Option<&str> {
    Some(trim(v.as_str()?)).filter(|s| !s.is_empty())
}

/// The items of a field, none when it is not a list.
pub(crate) fn items<'a>(record: &'a Value, key: &str) -> &'a [Value] {
    record.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `encodeURIComponent(s)`.
pub(crate) fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || "-_.!~*'()".contains(c) { out.push(c) } else { push_escaped(&mut out, c) }
    }
    out
}

/// Whether it is the whole address of something on the web.
pub(crate) fn is_web(url: &str) -> bool {
    crate::js::re!(r"(?i)^https?://").is_match(url)
}

/// An address on the web, if it is a valid one; never a `javascript:` or `data:` one.
pub(crate) fn web_url(s: &str) -> Option<url::Url> {
    url::Url::parse(s).ok().filter(|_| is_web(s))
}
