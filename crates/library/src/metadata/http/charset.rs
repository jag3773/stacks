//! The bytes of an answer as text. The plugin reads every answer as UTF-8; older sites still write
//! Latin-1, whose accents it loses.

use std::borrow::Cow;

use crate::js::re;

/// Windows-1252 from 0x80 to 0x9f, as browsers read it; the rest is Latin-1.
const WINDOWS_1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Text in the charset the content type names, else the page itself. Without either it is UTF-8, or
/// Windows-1252 when it is not valid UTF-8, as in browsers.
///
// ponytail: UTF-8, Latin-1 and Windows-1252 only; any other charset is read as UTF-8. `encoding_rs` knows
// them all, for the day a lookup needs one.
pub fn decode_text(body: &[u8], content_type: Option<&str>) -> String {
    if let Some(utf8) = body.strip_prefix(b"\xef\xbb\xbf") {
        return String::from_utf8_lossy(utf8).into_owned();
    }
    let named = |s: &str| Some(re!(r#"(?i)charset\s*=\s*["']?\s*([\w-]+)"#).captures(s)?[1].to_ascii_lowercase());
    let in_page = || named(&String::from_utf8_lossy(meta_tag(&body[..body.len().min(1024)])?));
    match content_type.and_then(named).or_else(in_page).as_deref() {
        Some(
            "iso-8859-1" | "iso8859-1" | "iso_8859-1" | "latin1" | "latin-1" | "l1" | "windows-1252" | "cp1252"
            | "x-cp1252" | "us-ascii" | "ascii",
        ) => windows_1252(body),
        Some(_) => String::from_utf8_lossy(body).into_owned(),
        None => match String::from_utf8_lossy(body) {
            Cow::Borrowed(text) => text.to_string(),
            Cow::Owned(_) => windows_1252(body),
        },
    }
}

/// The start of a page from its first `<meta` that names a charset.
fn meta_tag(head: &[u8]) -> Option<&[u8]> {
    let lower = head.to_ascii_lowercase();
    let find = |what: &[u8], from: usize| Some(from + lower[from..].windows(what.len()).position(|w| w == what)?);
    let mut from = 0;
    loop {
        let start = find(b"<meta", from)?;
        let end = find(b">", start).unwrap_or(head.len());
        if find(b"charset", start).is_some_and(|at| at < end) {
            return Some(&head[start..end]);
        }
        from = start + 1;
    }
}

fn windows_1252(body: &[u8]) -> String {
    body.iter().map(|b| if (0x80..0xa0).contains(b) { WINDOWS_1252[*b as usize - 0x80] } else { *b as char }).collect()
}
