//! Finding a text in the pages of a document: a PDF, a book, slides. A page is read as it is laid out, so a phrase
//! may be cut by the end of a line or of a page, a word by a hyphen, and quotes are curly. What is found is what the
//! RGA Search plugin finds, whose tests are below.

use std::ops::Range;

use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;

use crate::search::{FindOptions, broken};

mod grams;

pub use grams::indexed;
use grams::query_grams;

/// What may be between two words: spaces and line ends.
const GAP: &str = r"\s+";
/// The end of a line and the start of the next.
const LINE_BREAK: &str = r"[ \t]*\r?\n\s*";
const SOFT: char = '\u{ad}';
/// The hyphens that cut a word at the end of a line. Dashes do not: they mark a range (`1990–`, `1995`).
const HYPHENS: [char; 3] = ['-', '\u{2010}', SOFT];
/// Text of the next pages that is read after a page, in bytes: a phrase may go on there.
pub const BEYOND: usize = 1500;
/// Letters of a search that narrow the pages to read; the rest is only looked for in them.
const NARROWING: usize = 200;

/// A piece of a document: a page of a PDF, a slide, a part of a text that has none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    /// Counted from 1; `None` where the document has no pages to count.
    pub number: Option<usize>,
    /// Its lines, each ended by `\n`.
    pub text: String,
}

/// A place where a search was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// The page where it starts.
    pub page: Option<usize>,
    /// The lines it is on, as one.
    pub text: String,
    /// Where it is in `text`.
    pub at: Range<usize>,
}

/// A search, ready to be looked for in documents.
pub struct Wanted {
    pattern: Regex,
    grams: Vec<String>,
}

/// The text of a page as the index keeps it: accents in one code, ligatures in letters, no control characters.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.nfc() {
        match c {
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            '\r' | '\u{feff}' => {}
            '\n' | '\t' => out.push(c),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

impl Wanted {
    /// `None` when there is nothing to look for, or an expression that does not compile.
    pub fn new(query: &str, options: FindOptions) -> Option<Wanted> {
        // Pasted from a PDF, it may hold what `clean` takes out of the pages.
        let query: String = query.nfc().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if query.trim().is_empty() || broken(&query, options) {
            return None;
        }
        let pattern = if options.regex { query.clone() } else { phrase(&query) };
        let pattern = if options.word { format!(r"\b(?:{pattern})\b") } else { pattern };
        let pattern = RegexBuilder::new(&pattern).case_insensitive(!options.case).multi_line(true).build().ok()?;
        let grams = if options.regex { Vec::new() } else { query_grams(&query) };
        Some(Wanted { pattern, grams })
    }

    /// Groups of three letters that `indexed` has for every page where this is found. None when they cannot say:
    /// every page is then to be read.
    pub fn grams(&self) -> &[String] {
        &self.grams
    }

    /// The places that start in `page`; `next` is the text of the pages that follow (`beyond`). `from` is how much
    /// of the page an earlier place took, and what the last one takes of the next page is given back.
    pub fn find(&self, page: &Page, next: &str, from: usize) -> (Vec<Passage>, usize) {
        let whole = format!("{}{next}", page.text);
        let mut found = Vec::new();
        let (mut at, mut last) = (from.min(whole.len()), from);
        while !whole.is_char_boundary(at) {
            at += 1;
        }
        while let Some(hit) = self.pattern.find_at(&whole, at) {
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

/// Nothing more is wanted from the pages that follow. Less than a letter of room is none.
pub fn is_full(after: &str) -> bool {
    after.len() + 4 > BEYOND
}

/// The start of the pages after one, as far as a phrase that begins there may go.
pub fn beyond<'a>(pages: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    for text in pages {
        // Blank pages and blank lines are no part of a phrase.
        let text = if out.trim().is_empty() { text.trim_start() } else { text };
        let mut end = text.len().min(BEYOND - out.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        out.push_str(&text[..end]);
        if end < text.len() || is_full(&out) {
            break;
        }
    }
    out
}

/// The regular expression of a phrase: its words with any space between them, its quotes straight or curly, its words
/// whole or cut by a hyphen at the end of a line.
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

/// A letter of a script written without spaces: its lines end anywhere, with no hyphen.
fn is_unspaced(c: char) -> bool {
    matches!(c,
        // Thai, Lao, Myanmar, Khmer; the signs and letters of Chinese and Japanese, and their rare ones.
        '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}'
        | '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'
        | '\u{ff00}'..='\u{ffef}' | '\u{20000}'..='\u{3ffff}')
        && !c.is_whitespace()
}

/// The lines of `whole` a place is on, as one line.
fn passage(whole: &str, hit: Range<usize>, page: Option<usize>) -> Passage {
    let start = whole[..hit.start].rfind('\n').map_or(0, |at| at + 1);
    // One that ends with its line stays on it.
    let last = hit.end - whole[..hit.end].chars().next_back().map_or(0, char::len_utf8);
    let end = whole[last.max(hit.start)..].find('\n').map_or(whole.len(), |at| last.max(hit.start) + at);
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
