//! The tags of a page, one by one, told apart from its text as an HTML parser does.

use crate::js::re;

pub struct Tag {
    /// In lower case.
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub closes: bool,
    /// Written `<name/>`.
    pub closed: bool,
    pub attributes: usize,
}

/// The next tag from `at`, comments left out.
pub fn next_tag(s: &str, mut at: usize) -> Option<Tag> {
    loop {
        let start = at + s[at..].find('<')?;
        let rest = &s[start..];
        if rest.starts_with("<!--") {
            // `<!-->` is a whole comment.
            at = start + re!(r"^<!---?>|--!?>").find(rest)?.end();
        } else if let Some(m) = re!(r"^</?([a-zA-Z][^\t\n\f\r />]*)").captures(rest) {
            let name = m[1].to_ascii_lowercase();
            let tag = Tag { name, start, end: 0, closes: rest.starts_with("</"), closed: false, attributes: 0 };
            return read_attributes(tag, s.as_bytes(), start + m[0].len());
        } else {
            at = start + 1;
        }
    }
}

/// Where a tag's attributes are read.
#[derive(Clone, Copy, PartialEq)]
enum At {
    BeforeName,
    Name,
    AfterName,
    BeforeValue,
    Value,
}

/// Reads a tag from its attributes, at `at`, to its end.
fn read_attributes(mut tag: Tag, bytes: &[u8], mut at: usize) -> Option<Tag> {
    let mut state = At::BeforeName;
    loop {
        let b = *bytes.get(at)?;
        let next = match (state, b) {
            (_, b'>') => {
                tag.end = at + 1;
                tag.closed = state == At::BeforeName && bytes[at - 1] == b'/';
                return Some(tag);
            }
            (At::BeforeValue, b'"' | b'\'') => {
                at += 1 + bytes[at + 1..].iter().position(|q| *q == b)?;
                At::BeforeName
            }
            (At::BeforeName | At::BeforeValue | At::AfterName, b) if b.is_ascii_whitespace() => state,
            (At::Name, b) if b.is_ascii_whitespace() => At::AfterName,
            (At::Value, b) if b.is_ascii_whitespace() => At::BeforeName,
            (At::BeforeName | At::Name | At::AfterName, b'/') => At::BeforeName,
            (At::Name | At::AfterName, b'=') => At::BeforeValue,
            (At::BeforeValue | At::Value, _) => At::Value,
            _ => At::Name,
        };
        tag.attributes += usize::from(next == At::Name && state != At::Name);
        state = next;
        at += 1;
    }
}

/// Where the closing tag of a raw text is, the end of the page when it has none.
pub fn raw_end(s: &str, at: usize, name: &str) -> usize {
    match name {
        "plaintext" => s.len(),
        "script" => script_end(s, at),
        _ => {
            let is_end = |start: &usize| {
                let after = &s.as_bytes()[*start + 2..];
                after.get(..name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes()))
                    && after.get(name.len()).is_some_and(|b| b" \t\n\x0c\r/>".contains(b))
            };
            s[at..].match_indices("</").map(|(i, _)| at + i).find(is_end).unwrap_or(s.len())
        }
    }
}

/// In a script, a script written inside a comment does not end it.
fn script_end(s: &str, mut at: usize) -> usize {
    let (mut in_comment, mut in_script) = (false, false);
    while let Some(m) = re!(r"(?i)<!--|-->|</?script[ \t\n\f\r/>]").find_at(s, at) {
        at = m.end();
        match m.as_str() {
            // `<!-->` closes itself.
            "<!--" => (in_comment, at) = (true, m.start() + 2),
            "-->" => (in_comment, in_script) = (false, false),
            tag if tag.starts_with("</") && !in_script => return m.start(),
            tag => in_script = in_comment && !tag.starts_with("</"),
        }
    }
    s.len()
}
