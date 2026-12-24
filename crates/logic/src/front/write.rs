//! How a value is written in YAML: without quotes when nobody can misread it, as Obsidian does.

use std::sync::LazyLock;

use regex::Regex;

use super::PropertyValue;

/// What some YAML reader takes for a number or a time: `2020`, `1_000`, `007`, `1e3`, `0x1F`, `12:30`.
static NUMBER: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^[-+]?(\.?[0-9][0-9_,.]*(e[-+]?[0-9]+)?|0[xob][0-9a-f_]+|[0-9]+(:[0-9]+)+(\.[0-9]*)?)$").ok()
});

pub(super) fn looks_like_number(text: &str) -> bool {
    NUMBER.as_ref().is_none_or(|re| re.is_match(text))
}

/// Words that mean something else than themselves to one YAML reader or another.
fn is_word(text: &str) -> bool {
    let word = text.to_ascii_lowercase();
    let word = word.trim_start_matches(['-', '+']);
    ["~", "null", "true", "false", "yes", "no", "on", "off", ".nan", ".inf", "<<", "="].contains(&word)
}

/// Characters YAML ends a line at, forbids, or drops.
fn is_special(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}')
}

/// The text reads back as itself without quotes. `flow`: between brackets, where commas count.
fn is_plain(text: &str, flow: bool) -> bool {
    !text.is_empty()
        && text.trim() == text
        && !text.starts_with(['-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '"'])
        && !text.starts_with(['%', '@', '`'])
        && !text.ends_with(':')
        && ![": ", " #"].iter().any(|mark| text.contains(mark))
        && !text.contains(is_special)
        && !(flow && text.contains([',', '[', ']', '{', '}']))
        && !is_word(text)
        && !looks_like_number(text)
}

pub(super) fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if is_special(c) => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A text on one line, in quotes when it needs them or when `quote` asks.
pub(super) fn text(text: &str, flow: bool, quote: bool) -> String {
    if !quote && is_plain(text, flow) { text.to_string() } else { quoted(text) }
}

fn number(n: f64) -> String {
    if n.is_nan() {
        return ".nan".into();
    }
    if n.is_infinite() {
        return if n > 0. { ".inf" } else { "-.inf" }.into();
    }
    let plain = n.to_string();
    if plain.trim_start_matches('-').len() <= 15 || plain.contains('.') && plain.len() <= 24 {
        return plain;
    }
    // A longer row of digits reads as a code. A point and a sign make it a number to every YAML reader.
    let short = format!("{n:e}");
    let Some((digits, power)) = short.split_once('e') else { return plain };
    let point = if digits.contains('.') { "" } else { ".0" };
    let sign = if power.starts_with('-') { "" } else { "+" };
    format!("{digits}{point}e{sign}{power}")
}

/// A value that is not a list, on one line. Nothing is written for `Null`.
pub(super) fn one_line(value: &PropertyValue, quote: bool) -> String {
    match value {
        PropertyValue::Text(s) => text(s, false, quote),
        PropertyValue::Number(n) => number(*n),
        PropertyValue::Bool(b) => b.to_string(),
        PropertyValue::List(_) | PropertyValue::Null => String::new(),
    }
}

/// A text of several lines under `|`: the mark for the line of the key, and the lines. `None` when it would
/// not read back the same; quotes hold any text.
pub(super) fn block(text: &str, indent: &str, end: &str) -> Option<(&'static str, String)> {
    let (mark, body) = match text.strip_suffix('\n') {
        Some(body) => ("|", body),
        None => ("|-", text),
    };
    let blank = |line: &str| line.trim().is_empty();
    let first = body.split('\n').next()?;
    let odd = body.contains(|c| is_special(c) && c != '\n' && c != '\t')
        || first.starts_with([' ', '\t'])
        || blank(first)
        || body.split('\n').any(|line| blank(line) && !line.is_empty())
        || body.ends_with('\n');
    if odd || !text.contains('\n') {
        return None;
    }
    let line = |line: &str| if line.is_empty() { end.to_string() } else { format!("{indent}{line}{end}") };
    Some((mark, body.split('\n').map(line).collect()))
}
