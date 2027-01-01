use std::ops::Range;

use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;

use crate::search::{FindOptions, broken};

mod grams;

pub use grams::indexed;
use grams::query_grams;

const GAP: &str = r"\s+";
const LINE_BREAK: &str = r"[ \t]*\r?\n\s*";
const SOFT: char = '\u{ad}';
const HYPHENS: [char; 3] = ['-', '\u{2010}', SOFT];
pub const BEYOND: usize = 1500;
const NARROWING: usize = 200;
const AROUND: usize = 500;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub number: Option<usize>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    pub page: Option<usize>,
    pub text: String,
    pub at: Range<usize>,
}

pub struct Wanted {
    pattern: Regex,
    grams: Vec<String>,
}

fn ligature(c: char) -> Option<&'static str> {
    Some(match c {
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' | 'ﬆ' => "st",
        _ => return None,
    })
}

fn spelled_out(query: &str) -> String {
    let mut out = String::with_capacity(query.len());
    for c in query.chars() {
        match ligature(c) {
            Some(letters) => out.push_str(letters),
            None => out.push(c),
        }
    }
    out
}

pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfc() {
        if let Some(letters) = ligature(c) {
            out.push_str(letters);
            continue;
        }
        match c {
            '\r' | '\u{feff}' => {}
            '\n' | '\t' => out.push(c),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

impl Wanted {
    pub fn new(query: &str, options: FindOptions) -> Option<Wanted> {
        let query: String = query.nfc().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let query = if options.regex { query } else { spelled_out(&query) };
        if query.trim().is_empty() || broken(&query, options) {
            return None;
        }
        let pattern = if options.regex { query.clone() } else { phrase(&query) };
        let pattern = if options.word { format!(r"\b(?:{pattern})\b") } else { pattern };
        let pattern = RegexBuilder::new(&pattern).case_insensitive(!options.case).multi_line(true).build().ok()?;
        let grams = if options.regex { Vec::new() } else { query_grams(&query) };
        Some(Wanted { pattern, grams })
    }

    pub fn grams(&self) -> &[String] {
        &self.grams
    }

    pub fn find(&self, page: &Page, next: &str, from: usize, most: usize) -> (Vec<Passage>, usize) {
        let whole = format!("{}{next}", page.text);
        let mut found = Vec::new();
        let (mut at, mut last) = (from.min(whole.len()), from);
        while !whole.is_char_boundary(at) {
            at += 1;
        }
        while found.len() < most
            && let Some(hit) = self.pattern.find_at(&whole, at)
        {
            if hit.start() >= page.text.len() {
                break;
            }
            if hit.is_empty() {
                let Some(c) = whole[hit.start()..].chars().next() else { break };
                at = hit.start() + c.len_utf8();
                continue;
            }
            found.push(passage(&whole, hit.range(), page.number));
            (at, last) = (hit.end(), hit.end());
        }
        (found, last.saturating_sub(page.text.len()))
    }
}

pub fn is_full(after: &str) -> bool {
    after.len() + 4 > BEYOND
}

pub fn beyond<'a>(pages: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for text in pages {
        if lengthen(&mut out, text) {
            break;
        }
    }
    out
}

pub fn lengthen(after: &mut String, text: &str) -> bool {
    let text = if after.trim().is_empty() { text.trim_start() } else { text };
    let end = text.floor_char_boundary(BEYOND - after.len());
    after.push_str(&text[..end]);
    end < text.len() || is_full(after)
}

pub fn carried(text: &str, after: &str) -> String {
    let whole = format!("{text}{after}");
    let (blank, rest) = whole.split_at(whole.len() - whole.trim_start().len());
    let some = |text: &str| text[..text.floor_char_boundary(BEYOND)].to_string();
    some(blank) + &some(rest)
}

fn phrase(query: &str) -> String {
    let in_word = format!(r"(?:\x{{AD}}(?:{LINE_BREAK})?|[-\x{{2010}}]{LINE_BREAK})?");
    let between = format!("(?:{LINE_BREAK})?");
    let hyphen = format!(r"[-\x{{2010}}\x{{2011}}\x{{AD}}](?:{LINE_BREAK})?");
    let word = |word: &str| {
        let mut out = String::new();
        let mut letters = word.chars().peekable();
        while let Some(c) = letters.next() {
            match c {
                '\'' | '‘' | '’' => out.push_str("['‘’]"),
                '"' | '“' | '”' => out.push_str("[\"“”]"),
                c if is_hyphen(c) => out.push_str(&hyphen),
                c => out.push_str(&regex::escape(&c.to_string())),
            }
            let Some(&next) = letters.peek() else { continue };
            if c.is_alphanumeric() && next.is_alphanumeric() {
                out.push_str(&in_word);
            }
            if is_unspaced(c) && is_unspaced(next) {
                out.push_str(&between);
            }
        }
        out
    };
    query.split_whitespace().map(word).collect::<Vec<_>>().join(GAP)
}

fn is_hyphen(c: char) -> bool {
    HYPHENS.contains(&c) || c == '\u{2011}'
}

fn is_unspaced(c: char) -> bool {
    matches!(c,
        '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
        && !c.is_whitespace()
}

fn passage(whole: &str, hit: Range<usize>, page: Option<usize>) -> Passage {
    let hit = hit.start..whole.floor_char_boundary(hit.end.min(hit.start + AROUND));
    let first = whole.ceil_char_boundary(hit.start.saturating_sub(AROUND));
    let furthest = whole.floor_char_boundary(hit.end + AROUND);
    let start = whole[first..hit.start].rfind('\n').map_or(first, |at| first + at + 1);
    let last = hit.end - whole[..hit.end].chars().next_back().map_or(0, char::len_utf8);
    let end = whole[last.max(hit.start)..furthest].find('\n').map_or(furthest, |at| last.max(hit.start) + at);
    let mut text = String::new();
    let (mut from, mut to) = (0, 0);
    let mut at = start;
    for line in whole[start..end].split('\n') {
        let shown = line.trim();
        if !shown.is_empty() {
            let apart = !(text.ends_with(is_unspaced) && shown.starts_with(is_unspaced));
            if !text.is_empty() && !text.ends_with(HYPHENS) && apart {
                text.push(' ');
            }
            let lead = at + line.len() - line.trim_start().len();
            let moved = |place: usize| text.len() + place.clamp(lead, lead + shown.len()) - lead;
            if hit.start < at + line.len() + 1 && hit.start >= at {
                from = moved(hit.start);
            }
            if hit.end > at {
                to = moved(hit.end);
            }
            text.push_str(shown);
        }
        at += line.len() + 1;
    }
    Passage { page, at: from.min(to)..to, text }
}

#[cfg(test)]
mod tests;
