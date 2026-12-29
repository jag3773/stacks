//! JSON as JavaScript reads it.

use std::borrow::Cow;

use serde_json::Value;

/// A JSON text, or `None` when it is not one. Values nested more than a hundred deep are refused, so that
/// a hostile text cannot exhaust the stack.
pub fn parse_json(s: &str) -> Option<Value> {
    serde_json::from_str(s).ok().or_else(|| serde_json::from_str(&without_half_characters(s)?).ok())
}

/// A site that shortens its texts may cut an emoji in two: `\ud83d` without its second half. JavaScript
/// takes it, serde does not. `None` when there is none.
fn without_half_characters(s: &str) -> Option<String> {
    let unit = |s: &str| u16::from_str_radix(s.strip_prefix("\\u")?.get(..4)?, 16).ok();
    let mut out = String::with_capacity(s.len());
    let mut changed = false;
    let mut rest = s;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // An escape: `\uXXXX`, two of them for one character, or a backslash and one character.
        let (escape, length): (Cow<str>, usize) = match unit(rest) {
            Some(0xd800..0xdc00) if matches!(unit(&rest[6..]), Some(0xdc00..0xe000)) => (rest[..12].into(), 12),
            Some(0xd800..0xe000) => {
                changed = true;
                ("\\ufffd".into(), 6)
            }
            Some(_) => (rest[..6].into(), 6),
            None => {
                let length = 1 + rest[1..].chars().next().map_or(0, char::len_utf8);
                (rest[..length].into(), length)
            }
        };
        out.push_str(&escape);
        rest = &rest[length..];
    }
    out.push_str(rest);
    changed.then_some(out)
}
