use std::collections::BTreeMap;

use logic::front::PropertyValue;
use regex::Captures;
use url::Url;

use crate::js::{collapse_space, is_space, push_escaped, re, trim};

pub type TemplateValues<'a> = BTreeMap<&'a str, PropertyValue>;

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
            None => {
                kept.push_str(whole.as_str());
                rest = after;
            }
        }
    }
    kept.push_str(rest);
    re!(r"\{\{(\w+)\}\}").replace_all(&kept, |m: &Captures| value(&m[1])).into_owned()
}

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

pub fn markdown_safe_url(address: &str) -> Option<String> {
    let url = Url::parse(address).ok().filter(|u| matches!(u.scheme(), "http" | "https"))?;
    if !re!(r"(?i)^([a-z0-9_-]+\.)*[a-z0-9_-]+$|^\[[0-9a-f:.]+\]$").is_match(url.host_str()?) {
        return None;
    }
    let part = |mark: &str, s: Option<&str>| s.filter(|s| !s.is_empty()).map(|s| format!("{mark}{s}"));
    let rest = [Some(url.path().to_string()), part("?", url.query()), part("#", url.fragment())];
    let mut out = url.origin().ascii_serialization();
    let rest: String = rest.into_iter().flatten().collect();
    for (i, c) in rest.char_indices() {
        let escape = || rest.as_bytes().get(i + 1..i + 3).is_some_and(|hex| hex.iter().all(u8::is_ascii_hexdigit));
        if "`()[]<>!*_|$'\"{}^\\~ ".contains(c) || c == '%' && !escape() {
            push_escaped(&mut out, c);
        } else {
            out.push(c);
        }
    }
    Some(out)
}

pub const MAX_FILENAME_BYTES: usize = 200;

pub fn safe_filename(name: &str) -> String {
    let forbidden = |c: char| c.is_control() || r#"\/:*?"<>|#^[]"#.contains(c);
    let cleaned = collapse_space(&name.replace(forbidden, " "));
    let edge = |c: char| c == '.' || is_space(c);
    let cleaned = cleaned.trim_start_matches(edge);
    let end = (0..=cleaned.len().min(MAX_FILENAME_BYTES)).rev().find(|i| cleaned.is_char_boundary(*i)).unwrap_or(0);
    let out = cleaned[..end].trim_end_matches(edge);
    let stem = &out[..out.find('.').unwrap_or(out.len())];
    let device = stem.trim_end_matches(is_space);
    if re!(r"(?i)^(con|prn|aux|nul|com[0-9¹²³]|lpt[0-9¹²³])$").is_match(device) {
        return format!("{device}_{}", &out[stem.len()..]);
    }
    out.to_string()
}
