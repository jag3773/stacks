//! Reads XML and HTML loosely, as far as metadata and running text go: the files of ebook tools are often
//! not valid. Every pass goes once over the text, however hostile.

use std::{cell::RefCell, collections::HashMap, ops::Range};

use regex::{Captures, Regex};

use crate::js::{collapse_space, re, regex, trim};

/// The text with its character references decoded. One it does not know stays as written.
pub fn decode_xml(s: &str) -> String {
    let decode = |m: &Captures| {
        let name = &m[1];
        let number = match name.strip_prefix('#') {
            Some(n) if n.starts_with(['x', 'X']) => u32::from_str_radix(&n[1..], 16).ok(),
            Some(n) => n.parse().ok(),
            None => {
                let known = match name.to_ascii_lowercase().as_str() {
                    "amp" => "&",
                    "lt" => "<",
                    "gt" => ">",
                    "quot" => "\"",
                    "apos" => "'",
                    "nbsp" => " ",
                    _ => &m[0],
                };
                return known.to_string();
            }
        };
        match number.map(|n| (n, char::from_u32(n))) {
            None | Some((0 | 0x11_0000.., _)) => m[0].to_string(),
            // Half of a character: JavaScript writes it so.
            Some((_, c)) => c.unwrap_or(char::REPLACEMENT_CHARACTER).to_string(),
        }
    };
    re!(r"&(#[xX][0-9a-fA-F]+|#\d+|[a-zA-Z]+);").replace_all(s, decode).into_owned()
}

/// Markup as plain text: the end of a block is a line end, tags go, references are decoded.
pub fn markup_text(xml: &str) -> String {
    let text = without_code(xml);
    let text =
        re!(concat!(r"(?i)</(?:p|div|h[1-6]|li|tr|text:p|text:h|w:p)>", r"|<br\b[^>]*>|<w:br\b[^>]*>|<w:tab\b[^>]*>"))
            .replace_all(&text, "\n");
    let text = decode_xml(&re!("<[^>]+>").replace_all(&text, ""));
    let text = re!(r"[ \t\x{a0}]+").replace_all(&text, " ");
    trim(&re!(r"\n\s*\n+").replace_all(&text, "\n")).to_string()
}

/// A space in place of each script and style sheet.
fn without_code(html: &str) -> String {
    let mut ends = ["script", "style"].map(|name| closing_tags(html, &[name]).remove(name).unwrap_or_default());
    // Taken from the end, so that each search goes on where the last one stopped.
    ends.iter_mut().for_each(|ends| ends.reverse());
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    for m in re!(r"(?i)<(script|style)\b").captures_iter(html) {
        let open = m.get_match();
        let ends = &mut ends[usize::from(m[1].eq_ignore_ascii_case("style"))];
        while ends.last().is_some_and(|end| end.start < open.end()) {
            ends.pop();
        }
        if let Some(end) = ends.last().filter(|_| open.start() >= at) {
            out.push_str(&html[at..open.start()]);
            out.push(' ');
            at = end.end;
        }
    }
    out.push_str(&html[at..]);
    out
}

/// `regex`, compiled once for each pattern: a workbook asks for the same two in every cell. The names come from the code,
/// so they are few.
fn compiled(pattern: String) -> Regex {
    thread_local!(static KNOWN: RefCell<HashMap<String, Regex>> = RefCell::default());
    KNOWN.with_borrow_mut(|known| known.entry(pattern).or_insert_with_key(|pattern| regex(pattern)).clone())
}

/// Where the closing tags of these names are, by their whole name in small letters, any prefix.
fn closing_tags(xml: &str, names: &[&str]) -> HashMap<String, Vec<Range<usize>>> {
    let mut out: HashMap<String, Vec<Range<usize>>> = HashMap::new();
    for m in compiled(format!(r"(?i)</((?:[\w-]+:)?(?:{}))\s*>", names.join("|"))).captures_iter(xml) {
        out.entry(m[1].to_ascii_lowercase()).or_default().push(m.get_match().range());
    }
    out
}

/// An element, without what it holds but text: its attributes and its content, as written.
pub struct Element<'a> {
    pub attributes: &'a str,
    pub content: &'a str,
}

/// The elements of this name, whatever its prefix, in order. One inside another of the same name is not
/// seen, and one never closed is skipped.
pub fn elements<'a>(xml: &'a str, name: &str) -> Vec<Element<'a>> {
    let ends = closing_tags(xml, &[name]);
    let open = compiled(format!(r"(?i)<((?:[\w-]+:)?{name})\b([^>]*)>"));
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(m) = open.captures_at(xml, at) {
        let tag = m.get_match();
        at = tag.end();
        let attributes = m.get(2).map_or("", |a| a.as_str());
        if let Some(attributes) = attributes.strip_suffix('/') {
            out.push(Element { attributes, content: "" });
            continue;
        }
        let ends = ends.get(&m[1].to_ascii_lowercase()).map_or(&[][..], Vec::as_slice);
        if let Some(end) = ends.get(ends.partition_point(|end| end.start < at)) {
            out.push(Element { attributes, content: &xml[at..end.start] });
            at = end.end;
        }
    }
    out
}

/// The value of an attribute, whatever its prefix.
pub fn attribute(attributes: &str, name: &str) -> Option<String> {
    let each = re!(r#"(?:^|\s)(?:[\w-]+:)?([\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')"#);
    let m = each.captures_iter(attributes).find(|m| m[1].eq_ignore_ascii_case(name))?;
    Some(decode_xml(m.get(2).or(m.get(3))?.as_str()))
}

/// The text of an element's content, on one line; `None` when there is none.
pub fn one_line(content: &str) -> Option<String> {
    Some(collapse_space(&markup_text(content))).filter(|text| !text.is_empty())
}

/// The text of the first element of this name that has one.
pub fn first_text(xml: &str, name: &str) -> Option<String> {
    one_line(elements(xml, name).first()?.content)
}
