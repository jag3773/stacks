//! Text as JavaScript handles it. The library's rules were written for JavaScript, whose patterns,
//! spaces, numbers and URL escapes differ a little from Rust's; a vault is shared with the plugin, so
//! both must read and write the same thing.

use regex::Regex;

/// JavaScript's `\s`: a byte-order mark is one, the C1 control "next line" is not.
pub fn is_space(c: char) -> bool {
    c == '\u{feff}' || c != '\u{85}' && c.is_whitespace()
}

/// `s.trim()`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// On one line, with one space where there were several: `s.replace(/\s+/g, " ").trim()`.
pub fn collapse_space(s: &str) -> String {
    s.split(is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A pattern of the plugin, with `\s`, `\d`, `\w`, `\b` and `.` as JavaScript means them. Case is ignored
/// through `(?i)` at its start. A `[` in a class must be escaped, and there is no lookaround.
///
/// Only for patterns written in the code: it panics on one that is not valid.
pub fn regex(pattern: &str) -> Regex {
    let mut out = String::with_capacity(pattern.len() * 2);
    let mut in_class = false;
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('s') => out.push_str(r"[[\s--\x85]\x{feff}]"),
                Some('S') => out.push_str(r"[^[\s--\x85]\x{feff}]"),
                Some('d') => out.push_str("[0-9]"),
                Some('w') => out.push_str("[0-9A-Za-z_]"),
                Some('b') if !in_class => out.push_str(r"(?-u:\b)"),
                Some(escaped) => out.extend(['\\', escaped]),
                None => out.push('\\'),
            },
            '.' if !in_class => out.push_str(r"[^\n\r\x{2028}\x{2029}]"),
            _ => {
                in_class = c == '[' || in_class && c != ']';
                out.push(c);
            }
        }
    }
    Regex::new(&out).unwrap_or_else(|e| panic!("{e}"))
}

/// A pattern compiled once, where it is used: `re!(r"\d+")`.
macro_rules! re {
    ($pattern:expr) => {{
        static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::js::regex($pattern));
        &*RE
    }};
}
pub(crate) use re;

/// `String(n)`: no decimal point on a whole number, an exponent on the very large and very small.
pub fn number(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0. { "Infinity" } else { "-Infinity" }.to_string();
    }
    if n == 0. {
        return "0".to_string();
    }
    if (1e-6..1e21).contains(&n.abs()) {
        return n.to_string();
    }
    let written = format!("{n:e}");
    if written.contains("e-") { written } else { written.replace('e', "e+") }
}

/// What `encodeURI` leaves alone beside letters and digits.
const URI_SAFE: &str = ";/?:@&=+$,#-_.!~*'()";

/// `encodeURI(s)`.
pub fn encode_uri(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || URI_SAFE.contains(c) { out.push(c) } else { push_escaped(&mut out, c) }
    }
    out
}

/// A character as `%XX`, one for each of its UTF-8 bytes.
pub(crate) fn push_escaped(out: &mut String, c: char) {
    for b in c.encode_utf8(&mut [0; 4]).bytes() {
        out.push_str(&format!("%{b:02X}"));
    }
}

/// `decodeURIComponent(s)`; `None` where it throws, on an escape that is cut or is not UTF-8.
pub fn decode_uri_component(s: &str) -> Option<String> {
    decode(s, "")
}

/// `decodeURI(s)`: the escapes of characters that have a meaning in a URL stay as they are written.
pub fn decode_uri(s: &str) -> Option<String> {
    decode(s, ";/?:@&=+$,#")
}

fn decode(s: &str, kept: &str) -> Option<String> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut bytes = vec![escaped_byte(rest)?];
        let length = match bytes[0] {
            0..0x80 => 1,
            0xc0..0xe0 => 2,
            0xe0..0xf0 => 3,
            _ => 4,
        };
        for i in 1..length {
            bytes.push(escaped_byte(rest.get(i * 3..)?)?);
        }
        let decoded = std::str::from_utf8(&bytes).ok()?;
        let (escape, after) = rest.split_at(length * 3);
        out.push_str(if kept.contains(decoded) { escape } else { decoded });
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

/// The byte written `%XX` at the start of `s`.
fn escaped_byte(s: &str) -> Option<u8> {
    let hex = s.strip_prefix('%')?.get(..2)?;
    hex.bytes().all(|b| b.is_ascii_hexdigit()).then(|| u8::from_str_radix(hex, 16).ok())?
}
