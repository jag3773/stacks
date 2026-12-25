//! What a new note is made from: its body, out of a small template, and names safe for a file, a link or
//! Markdown.
//!
//! In a template, `{{name}}` is a value, or nothing; `{{#name}}…{{/name}}` is kept only when `name` has
//! one.

use std::collections::BTreeMap;

use logic::front::PropertyValue;
use regex::Captures;
use url::Url;

use crate::js::{collapse_space, is_space, push_escaped, re, trim};

pub type TemplateValues<'a> = BTreeMap<&'a str, PropertyValue>;

/// The body of a note when the vault gives no template. The plugin writes the same one.
pub const DEFAULT_TEMPLATE: &str =
    "# {{title}}\n{{#abstract}}\n## Abstract\n{{abstract}}\n{{/abstract}}\n## Annotations\n";

pub fn render_template(template: &str, values: &TemplateValues) -> String {
    let value = |name: &str| values.get(name).map(PropertyValue::text).unwrap_or_default();
    let mut kept = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = re!(r"\{\{#(\w+)\}\}").captures(rest) {
        let (whole, name) = (open.get_match(), &open[1]);
        let close = format!("{{{{/{name}}}}}");
        let after = &rest[whole.end()..];
        kept.push_str(&rest[..whole.start()]);
        match after.split_once(&close) {
            Some((inner, next)) => {
                if !trim(&value(name)).is_empty() {
                    kept.push_str(inner);
                }
                rest = next;
            }
            // Never closed: it is text.
            None => {
                kept.push_str(whole.as_str());
                rest = after;
            }
        }
    }
    kept.push_str(rest);
    re!(r"\{\{(\w+)\}\}").replace_all(&kept, |m: &Captures| value(&m[1])).into_owned()
}

/// Escapes a text that came from elsewhere before it goes into a note, so that a crafted title or
/// abstract cannot bring HTML, code that another tool would run, remote images or links.
pub fn escape_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.replace("\r\n", "\n").chars() {
        match c {
            '\n' => out.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '!' | '|' | '$' | '%' | '#' => out.extend(['\\', c]),
            _ => out.push(c),
        }
    }
    out
}

/// A web address safe in Markdown, as plain text and as the destination of a link: the characters
/// Markdown reads as syntax are percent-encoded, which servers take for the same address. `None` for
/// anything but http and https.
pub fn markdown_safe_url(address: &str) -> Option<String> {
    let url = Url::parse(address).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    // The host cannot be encoded, and URLs allow backticks and parentheses in one: only ordinary names
    // and addresses pass.
    if !re!(r"(?i)^([a-z0-9_-]+\.)*[a-z0-9_-]+$|^\[[0-9a-f:.]+\]$").is_match(url.host_str()?) {
        return None;
    }
    let part = |mark: &str, s: Option<&str>| s.filter(|s| !s.is_empty()).map(|s| format!("{mark}{s}"));
    let rest = [Some(url.path().to_string()), part("?", url.query()), part("#", url.fragment())];
    // The origin leaves out any `user:password@`.
    let mut out = url.origin().ascii_serialization();
    let rest: String = rest.into_iter().flatten().collect();
    for (i, c) in rest.char_indices() {
        let escape = || rest.as_bytes().get(i + 1..i + 3).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
        // A `%` that escapes nothing could start a comment (`%%`).
        if "`()[]<>!*_|$'\"{}^\\~ ".contains(c) || c == '%' && !escape() {
            push_escaped(&mut out, c);
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// The longest name `safe_filename` gives, in UTF-8 bytes. Common disks take 255 for one name; this
/// leaves room for a suffix such as " 12" and an extension.
pub const MAX_FILENAME_BYTES: usize = 200;

/// A name every system accepts for a file. It may be empty, when nothing of the name can be kept.
pub fn safe_filename(name: &str) -> String {
    let forbidden = |c: char| c.is_control() || r#"\/:*?"<>|#^[]"#.contains(c);
    let cleaned = collapse_space(&name.replace(forbidden, " "));
    let edge = |c: char| c == '.' || is_space(c);
    // A dot at the start hides the file.
    let cleaned = cleaned.trim_start_matches(edge);
    let end = (0..=cleaned.len().min(MAX_FILENAME_BYTES)).rev().find(|i| cleaned.is_char_boundary(*i)).unwrap_or(0);
    // Dots and spaces at the end are refused by Windows.
    let out = cleaned[..end].trim_end_matches(edge);
    // Windows takes `NUL`, `NUL.tar` and `NUL .tar.gz` all for the device: the part before the first dot
    // is what must change.
    let stem = &out[..out.find('.').unwrap_or(out.len())];
    let device = stem.trim_end_matches(is_space);
    if re!(r"(?i)^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])$").is_match(device) {
        return format!("{device}_{}", &out[stem.len()..]);
    }
    out.to_string()
}
