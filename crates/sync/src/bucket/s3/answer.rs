//! What the statuses and error codes of S3 services mean. They differ from one service to the next: what is here was
//! read in the documentation of Amazon and Cloudflare, or recorded from MinIO (`tests/fixtures/s3`).

use logic::lang::tr;

use crate::{bucket::http::Response, error::BucketError};

/// The longest text of a server shown to the user.
const MOST_TEXT: usize = 200;

/// The code and the message of an error: `<Error><Code>NoSuchKey</Code><Message>…</Message></Error>`. Empty for a body
/// that is not one.
pub fn code(response: &Response) -> (String, String) {
    let body = String::from_utf8_lossy(&response.body);
    // ponytail: two fields found by their names, not XML read. An XML reader if a third one is ever needed.
    let field = |name: &str| {
        let after = body.split_once(&format!("<{name}>"))?.1;
        Some(plain(after.split_once(&format!("</{name}>"))?.0))
    };
    if !body.contains("<Error") {
        return Default::default();
    }
    (field("Code").unwrap_or_default(), field("Message").unwrap_or_default())
}

/// One line, short, with its XML escapes undone.
fn plain(text: &str) -> String {
    let text = text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    let text = text.replace("&#39;", "'").replace("&#34;", "\"").replace("&amp;", "&");
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MOST_TEXT).collect()
}

/// Why a request was not done. Not for what has a meaning of its own: 412 on a write, `NoSuchKey` and 416 on a read.
pub fn failure(response: &Response) -> BucketError {
    let (code, message) = code(response);
    let said = || match (code.as_str(), message.as_str()) {
        ("", "") => format!("HTTP {}", response.status),
        (code, "") => code.to_string(),
        (_, message) => message.to_string(),
    };
    match (response.status, code.as_str()) {
        (_, "NoSuchBucket") => BucketError::NoBucket,
        (_, "RequestTimeTooSkewed" | "ExpiredRequest" | "RequestExpired") => BucketError::Clock,
        (403, _) if out_of_time(&message) => BucketError::Clock,
        (408, _) | (_, "RequestTimeout") => BucketError::Timeout,
        // The body did not arrive whole: the network, not the request.
        (_, "IncompleteBody" | "ClientDisconnect") => BucketError::Offline(said()),
        (409, "ConditionalRequestConflict" | "OperationAborted") | (429, _) | (500 | 502..=504 | 520..=529, _) => {
            BucketError::Busy(format!("{}: {}", tr("the bucket is busy", "le bucket est occupé"), said()))
        }
        // Cloudflare says the first for a wrong key, Amazon the others for a token that ended.
        (401 | 403, _) | (_, "ExpiredToken" | "InvalidToken" | "ObjectLockedByBucketPolicy") => {
            BucketError::Refused(said())
        }
        (300..=399, _) => {
            let text = tr(
                "the bucket is at another address: check its endpoint and its region",
                "le bucket est à une autre adresse : vérifiez son adresse et sa région",
            );
            BucketError::Other(format!("{text} ({})", said()))
        }
        _ => BucketError::Other(format!("{}: {}", tr("the bucket answered", "le bucket a répondu"), said())),
    }
}

/// Amazon and MinIO give no code of its own to a signed address used too late or too early, only these words.
fn out_of_time(message: &str) -> bool {
    let message = message.to_lowercase();
    ["request has expired", "not yet valid", "not valid yet"].iter().any(|words| message.contains(words))
}

/// The part of an object that was asked for, from byte `at` over `len`: from an answer that has it alone (206), or the
/// whole object (200) from a service that does not read `Range`. Shorter if the object ends before.
pub fn part(response: Response, at: u64, len: u64) -> Result<Vec<u8>, BucketError> {
    let wrong = || {
        BucketError::Other(
            tr("the bucket sent another part than the one asked", "le bucket a envoyé une autre partie que demandé")
                .to_string(),
        )
    };
    if response.status != 206 {
        let end = at.saturating_add(len).min(response.body.len() as u64);
        let (from, to) = (at.min(end) as usize, end as usize);
        return Ok(response.body[from..to].to_vec());
    }
    // `bytes 10-19/200`
    let range = response.header("content-range").and_then(|r| r.trim().strip_prefix("bytes ")).ok_or_else(wrong)?;
    let (from, rest) = range.split_once('-').ok_or_else(wrong)?;
    let to = rest.split('/').next().and_then(|to| to.parse::<u64>().ok()).ok_or_else(wrong)?;
    let whole = to.checked_sub(at).and_then(|n| n.checked_add(1)) == Some(response.body.len() as u64);
    if from.parse() != Ok(at) || !whole || response.body.len() as u64 > len {
        return Err(wrong());
    }
    Ok(response.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Response {
        Response { status, headers: Vec::new(), body: body.as_bytes().to_vec() }
    }

    #[test]
    fn an_error_is_read_even_when_it_is_not_one() {
        let of = |body: &str| code(&answer(400, body));
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            of("<?xml?><Error><Code>A</Code><Message>b &lt;c&gt;\n&amp;lt;</Message></Error>"),
            pair("A", "b <c> &lt;")
        );
        for odd in ["", "<html>bad gateway</html>", "<Error>", "<Error><Code>A", "<Code>A</Code>", "\u{0}"] {
            assert_eq!(of(odd), pair("", ""), "{odd}");
        }
        assert_eq!(of(&format!("<Error><Message>{}</Message></Error>", "é".repeat(5000))).1.chars().count(), MOST_TEXT);
    }

    #[test]
    fn a_page_that_is_no_answer_of_s3_still_says_something() {
        for (status, passes) in [(502, true), (503, true), (429, true), (404, false), (200, false), (501, false)] {
            let error = failure(&answer(status, "<html>"));
            assert_eq!(error.passes(), passes, "{status}");
            assert!(error.to_string().contains(&status.to_string()), "{error}");
        }
    }

    #[test]
    fn a_part_is_the_one_asked_for_or_refused() {
        let body = |status, range: Option<&str>, body: &[u8]| Response {
            status,
            headers: range.map(|r| ("Content-Range".to_string(), r.to_string())).into_iter().collect(),
            body: body.to_vec(),
        };
        assert_eq!(part(body(206, Some("bytes 2-4/9"), b"cde"), 2, 3), Ok(b"cde".to_vec()));
        // The object ends before.
        assert_eq!(part(body(206, Some("bytes 2-4/5"), b"cde"), 2, 30), Ok(b"cde".to_vec()));
        for (range, bytes) in [
            (Some("bytes 0-2/9"), &b"abc"[..]),
            (Some("bytes 2-4/9"), b"cd"),
            (Some("bytes 2-5/9"), b"cdef"),
            (Some("bytes 2-1/9"), b""),
            (Some("bytes 2-x"), b"cde"),
            (Some("nonsense"), b"cde"),
            (None, b"cde"),
        ] {
            assert!(part(body(206, range, bytes), 2, 3).is_err(), "{range:?}");
        }
        // The whole object, from a service that does not read `Range`.
        assert_eq!(part(body(200, None, b"abcdef"), 2, 3), Ok(b"cde".to_vec()));
        assert_eq!(part(body(200, None, b"abc"), 2, 3), Ok(b"c".to_vec()));
        assert_eq!(part(body(200, None, b"abc"), 9, u64::MAX), Ok(Vec::new()));
    }
}
