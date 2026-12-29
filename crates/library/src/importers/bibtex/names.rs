//! People as BibTeX writes them: "First von Last", "von Last, First" or "von Last, Jr, First", with
//! " and " between two. Braces protect a word, or a whole name, from being split.

use super::latex::{decode_latex, is_word_space};
use crate::{
    js::{is_space, trim},
    names::PersonName,
};

/// What a splitter finds where it looks, and its length in bytes.
enum At {
    Separator(usize),
    Text(usize),
}

/// Splits outside braces, keeping them in the pieces. Empty pieces are left out.
fn split_top(s: &str, look: impl Fn(&str) -> At) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start, mut at) = (0usize, 0, 0);
    while let Some(c) = s[at..].chars().next() {
        match c {
            '\\' => at += s[at + 1..].chars().next().map_or(0, char::len_utf8),
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => match look(&s[at..]) {
                At::Separator(length) => {
                    out.push(&s[start..at]);
                    at += length;
                    start = at;
                    continue;
                }
                At::Text(length) => {
                    at += length.max(c.len_utf8());
                    continue;
                }
            },
            _ => {}
        }
        at += c.len_utf8();
    }
    out.push(&s[start..]);
    out.into_iter().map(trim).filter(|piece| !piece.is_empty()).collect()
}

fn split_at(s: &str, separator: impl Fn(char) -> bool) -> Vec<&str> {
    split_top(s, |rest| match rest.chars().next() {
        Some(c) if separator(c) => At::Separator(c.len_utf8()),
        _ => At::Text(0),
    })
}

fn words(s: &str) -> Vec<&str> {
    split_at(s, is_word_space)
}

/// " and ", in any case. A run of spaces that is not one is skipped whole, so that it is read once.
fn and(rest: &str) -> At {
    let spaces = rest.len() - rest.trim_start_matches(is_space).len();
    let word = rest[spaces..].get(..3).filter(|word| spaces > 0 && word.eq_ignore_ascii_case("and"));
    let after = word.map_or("", |_| &rest[spaces + 3..]);
    match after.len() - after.trim_start_matches(is_space).len() {
        0 => At::Text(spaces),
        more => At::Separator(spaces + 3 + more),
    }
}

/// A word that starts in lower case, as "von" does. One in braces never counts.
fn is_lower_word(word: &str) -> bool {
    if word.starts_with('{') && !word.starts_with("{\\") {
        return false;
    }
    let text = decode_latex(word);
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| c.to_lowercase().eq([c]) && !c.to_uppercase().eq([c]))
}

/// One pair of braces holds the whole text.
fn is_whole(s: &str) -> bool {
    if !s.starts_with('{') || !s.ends_with('}') {
        return false;
    }
    let bytes = s.as_bytes();
    let (mut depth, mut at) = (0, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 && at < bytes.len() - 1 {
                    return false;
                }
            }
            _ => {}
        }
        at += 1;
    }
    true
}

fn is_others(name: &str) -> bool {
    trim(name).eq_ignore_ascii_case("others")
}

/// One name; `None` for "others", or when nothing of it can be read.
pub fn bib_name(raw: &str) -> Option<PersonName> {
    let s = trim(raw);
    if s.is_empty() || is_others(s) {
        return None;
    }
    let text = |words: &[&str]| Some(decode_latex(&words.join(" "))).filter(|t| !t.is_empty());
    let literal = |text: Option<String>| Some(PersonName { literal: Some(text?), ..PersonName::default() });
    if is_whole(s) {
        return literal(text(&[s]));
    }
    let parts = split_at(s, |c| c == ',');
    let family_part = words(parts.first()?);
    let (first, von, last, suffix);
    let given_part: Vec<String>;
    if parts.len() == 1 {
        let w = family_part;
        if w.len() <= 1 {
            return literal(text(&w));
        }
        let lower = |(i, word): (usize, &&str)| is_lower_word(word).then_some(i);
        let before_last = w[..w.len() - 1].iter().enumerate();
        let start = before_last.clone().find_map(lower);
        let end = before_last.rev().find_map(lower);
        let (start, end) = start.zip(end).map_or((w.len() - 1, w.len() - 1), |(a, b)| (a, b + 1));
        (first, von, last) = (text(&w[..start]), text(&w[start..end]), text(&w[end..]));
        suffix = None;
    } else {
        let w = family_part;
        let particles = w[..w.len().saturating_sub(1)].iter().take_while(|word| is_lower_word(word)).count();
        (von, last) = (text(&w[..particles]), text(&w[particles..]));
        suffix = if parts.len() >= 3 { text(&words(parts[1])) } else { None };
        given_part = parts[if parts.len() >= 3 { 2 } else { 1 }..].iter().map(|p| p.to_string()).collect();
        first = text(&words(&given_part.join(", ")));
    }
    if last.is_none() {
        return literal(first);
    }
    Some(PersonName { given: first, family: last, particle: von, suffix, literal: None })
}

/// The names of a list, and whether it ends with "and others".
pub fn bib_names(raw: &str) -> (Vec<PersonName>, bool) {
    let pieces = split_top(raw, and);
    (pieces.iter().filter_map(|p| bib_name(p)).collect(), pieces.iter().any(|p| is_others(p)))
}
