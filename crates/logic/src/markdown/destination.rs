//! The address of a Markdown link, `[text](address "title")`: where it is, what file it names, and how to write
//! another one in its place.

use std::{borrow::Cow, ops::Range};

/// The two parts of a `[text](address)`, without their marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Bracketed {
    pub text: Range<usize>,
    pub address: Range<usize>,
}

impl Bracketed {
    pub fn moved(self, by: usize) -> Bracketed {
        let shift = |r: Range<usize>| r.start + by..r.end + by;
        Bracketed { text: shift(self.text), address: shift(self.address) }
    }
}

/// Longest text, and longest address, of a link: a line of a million `[` is then read in one go.
const LONGEST: usize = 2000;

/// Most pictures in a text, and parentheses in an address, one inside the other: CommonMark asks for 32. Without
/// it, a line of `[a](` never closed is read again from each of them, `LONGEST` at a time.
const DEEPEST: usize = 32;

/// The link at the start of `rest`, a line from its `[`, and its length. A picture may have spaces in its address.
pub(super) fn bracketed(rest: &str, image: bool) -> Option<(Bracketed, usize)> {
    let close = text_end(rest)?;
    let from = close + 2;
    if rest.as_bytes().get(close + 1) != Some(&b'(') {
        return None;
    }
    let strict = address(rest, from).and_then(|address| Some((address.clone(), closing(rest, &address)?)));
    let (address, end) = strict.or_else(|| spaced(rest, from).filter(|_| image))?;
    (!address.is_empty()).then_some((Bracketed { text: 1..close, address }, end))
}

/// The `]` that closes the `[` at the start of `rest`. The text may hold pictures and code, no other link.
fn text_end(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    let (mut i, mut depth) = (1, 0);
    while i < b.len().min(LONGEST) {
        match b[i] {
            b'\\' => i += 1,
            b'`' => {
                let count = b[i..].iter().take_while(|c| **c == b'`').count();
                let mark = &rest[i..i + count];
                i += rest[i + count..].find(mark).map_or(count, |n| 2 * count + n) - 1;
            }
            b'[' if b[i - 1] == b'!' && depth < DEEPEST => depth += 1,
            b'[' => return None,
            b']' if depth == 0 => return Some(i),
            b']' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

/// The address from byte `from`: between `<` and `>`, or without a space and with its parentheses in pairs.
fn address(rest: &str, from: usize) -> Option<Range<usize>> {
    let b = rest.as_bytes();
    let start = from + b[from..].iter().take_while(|c| matches!(c, b' ' | b'\t')).count();
    let angle = b.get(start) == Some(&b'<');
    let start = start + usize::from(angle);
    let (mut i, mut depth) = (start, 0);
    while i < b.len() && i < start + 2 * LONGEST {
        match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
            b'>' if angle => return Some(start..i),
            b'<' if angle => return None,
            _ if angle => {}
            b' ' | b'\t' | b'\r' => return (depth == 0).then_some(start..i),
            b'(' if depth == DEEPEST => return None,
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(start..i),
            b')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

/// The end of the link after its address: a title if there is one, and `)`.
fn closing(rest: &str, address: &Range<usize>) -> Option<usize> {
    let after = rest[address.end..].strip_prefix('>').unwrap_or(&rest[address.end..]);
    let titled = after.trim_start_matches([' ', '\t']);
    let at = |left: &str| rest.len() - left.len() + 1;
    if titled.starts_with(')') {
        return Some(at(titled));
    }
    let mark = titled.chars().next().filter(|c| matches!(c, '"' | '\'' | '(') && titled.len() < after.len())?;
    let close = titled[1..].find(if mark == '(' { ')' } else { mark })? + 2;
    let left = titled[close..].trim_start_matches([' ', '\t']);
    left.starts_with(')').then(|| at(left))
}

/// `![a](my picture.png "title")`: CommonMark wants `<…>` around such an address; people write it anyway.
fn spaced(rest: &str, from: usize) -> Option<(Range<usize>, usize)> {
    let end = from + rest[from..].find(')')?;
    let address = rest[from..end].split(" \"").next()?;
    let start = from + address.len() - address.trim_start().len();
    Some((start..start + address.trim().len(), end + 1))
}

/// The address leads out of the vault: it starts with a protocol, `https:` or `zotero:`.
pub(super) fn is_outside(address: &str) -> bool {
    let Some((protocol, after)) = address.split_once(':') else { return false };
    // One letter would be a disk of Windows; `Part 1: x.md` has a space.
    protocol.len() > 1
        && protocol.starts_with(|c: char| c.is_ascii_alphabetic())
        && protocol.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
        && !after.starts_with([' ', '\t'])
}

/// The file that an address names and the heading after its `#`, both as they read: `%20` is a space.
pub(super) fn decode(address: &str) -> (Cow<'_, str>, Option<Cow<'_, str>>) {
    let (path, anchor) = split(address);
    (plain(path), anchor.map(plain))
}

pub(super) fn split(address: &str) -> (&str, Option<&str>) {
    address.split_once('#').map_or((address, None), |(path, anchor)| (path, Some(anchor)))
}

/// `part` without its `\` and `%` escapes. Escapes that make no text are left as they are.
fn plain(part: &str) -> Cow<'_, str> {
    let part = part.trim();
    if !part.contains(['\\', '%']) {
        return part.into();
    }
    let b = part.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = |at: usize| b.get(at).and_then(|c| (*c as char).to_digit(16));
        match (b[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (b'\\', ..) if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => {
                out.push(b[i + 1]);
                i += 2;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_or(part.into(), Cow::Owned)
}

/// `part`, a path or a heading, as it is written where `was` stood: between `<` and `>` (`angle`) spaces stay;
/// elsewhere they become `%20`, and accents are escaped if they were.
pub(super) fn encode(part: &str, was: &str, angle: bool) -> String {
    let accents =
        was.as_bytes().windows(2).any(|w| w[0] == b'%' && matches!(w[1], b'8'..=b'9' | b'a'..=b'f' | b'A'..=b'F'));
    let pairs = {
        let mut depth = 0i64;
        part.bytes().all(|c| {
            depth += i64::from(c == b'(') - i64::from(c == b')');
            depth >= 0
        }) && depth == 0
    };
    let mut out = String::with_capacity(part.len());
    for (i, c) in part.char_indices() {
        let coded = match c {
            ' ' => !angle,
            '(' | ')' => !angle && !pairs,
            '%' => part.as_bytes()[i + 1..].iter().take(2).filter(|c| c.is_ascii_hexdigit()).count() == 2,
            '<' | '>' | '#' | '\\' | '|' | '"' | '`' => true,
            _ => c.is_control() || accents && !c.is_ascii(),
        };
        if coded {
            let mut bytes = [0; 4];
            c.encode_utf8(&mut bytes).bytes().for_each(|b| out.push_str(&format!("%{b:02X}")));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<(&str, &str, usize)> {
        bracketed(text, false).map(|(b, end)| (&text[b.text], &text[b.address], end))
    }

    #[test]
    fn finds_the_address_of_a_link() {
        assert_eq!(read("[a](b.md) c"), Some(("a", "b.md", 9)));
        assert_eq!(read("[a]( <b c.md> ) d"), Some(("a", "b c.md", 15)));
        assert_eq!(read("[a](b.md \"t (x)\")"), Some(("a", "b.md", 17)));
        assert_eq!(read("[a](b_(c).md 't')"), Some(("a", "b_(c).md", 17)));
        assert_eq!(read("[a](b\\).md (t))"), Some(("a", "b\\).md", 15)));
        assert_eq!(read("[](b)"), Some(("", "b", 5)));
        assert_eq!(read("[![x](i.png)](b.md)"), Some(("![x](i.png)", "b.md", 19)));
        assert_eq!(read("[`]`](b.md)"), Some(("`]`", "b.md", 11)));
        for none in
            ["[a]", "[a] (b)", "[a]()", "[a](b c)", "[a](b", "[a](<b)", "[a [b](c)](d)", "[a](b \"c)", "[é", "[a](\\"]
        {
            assert_eq!(read(none), None, "{none}");
        }
        for (deep, whole) in [(DEEPEST, true), (DEEPEST + 1, false)] {
            let address = format!("[a]({}b{})", "(".repeat(deep), ")".repeat(deep));
            let pictures = format!("[{}{}](b)", "![".repeat(deep), "](c)".repeat(deep));
            assert_eq!((read(&address).is_some(), read(&pictures).is_some()), (whole, whole), "{deep}");
        }
        let spaced = "[a](my cat.png \"t\") x";
        assert_eq!(bracketed(spaced, true).map(|(b, end)| (&spaced[b.address], end)), Some(("my cat.png", 19)));
    }

    #[test]
    fn an_address_is_read_and_written_the_same_way() {
        assert_eq!(decode("../a%20b/caf%C3%A9.md#Un%20titre"), ("../a b/café.md".into(), Some("Un titre".into())));
        assert_eq!(decode("a\\(b%23.md"), ("a(b#.md".into(), None));
        // No text in these escapes.
        assert_eq!(decode("100%.md").0, "100%.md");
        assert_eq!(decode("a%FF.md").0, "a%FF.md");
        for name in ["a b.md", "é (1).md", "a) (b.md", "100%20.md", "a#b.md", "x|y\\z.md", "日本.md"] {
            for (was, angle) in [("old.md", false), ("ol%C3%A9.md", false), ("old", true)] {
                assert_eq!(decode(&encode(name, was, angle)).0, name);
            }
        }
        assert_eq!(encode("é b.md", "x.md", false), "é%20b.md");
        assert_eq!(encode("é b.md", "%C3%A0.md", false), "%C3%A9%20b.md");
        assert_eq!(encode("é b.md", "x.md", true), "é b.md");
    }

    #[test]
    fn a_protocol_leads_outside() {
        for address in ["https://x.org", "mailto:a@b.c", "zotero://select/1", "tel:1"] {
            assert!(is_outside(address), "{address}");
        }
        for address in ["a.md", "../a:b/c.md", "C:x.md", "Part 1: x.md", "é:x.md", ""] {
            assert!(!is_outside(address), "{address}");
        }
    }
}
