//! Finding a text in the pages of a document: a PDF, a book, slides. A page is read as it is laid out, so a phrase
//! may be cut by the end of a line or of a page, a word by a hyphen, and quotes are curly. What is found is what the
//! RGA Search plugin finds, whose tests are below.

use std::{collections::BTreeSet, ops::Range};

use regex::{Regex, RegexBuilder};
use unicode_normalization::UnicodeNormalization;

use crate::search::{FindOptions, broken};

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
        let query: String = query.nfc().collect();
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
        // Less than a letter of room is none.
        if end < text.len() || out.len() >= BEYOND {
            break;
        }
    }
    out
}

/// The regular expression of a phrase: its words with any space between them, its quotes straight or curly, its words
/// whole or cut by a hyphen at the end of a line.
fn phrase(query: &str) -> String {
    let in_word = format!(r"(?:\x{{AD}}(?:{LINE_BREAK})?|[-\x{{2010}}]{LINE_BREAK})?");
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
            if c.is_alphanumeric() && letters.peek().is_some_and(|next| next.is_alphanumeric()) {
                out.push_str(&in_word);
            }
        }
        out
    };
    query.split_whitespace().map(word).collect::<Vec<_>>().join(GAP)
}

fn is_hyphen(c: char) -> bool {
    HYPHENS.contains(&c) || c == '\u{2011}'
}

/// A letter whatever its case, the same for all those an expression that ignores case takes for one: `ς`, `σ` and `Σ`.
fn plain(c: char) -> impl Iterator<Item = char> {
    let c = match c {
        '‘' | '’' => '\'',
        '“' | '”' => '"',
        c => c,
    };
    let mut upper = c.to_uppercase();
    let c = match (upper.next(), upper.next()) {
        (Some(one), None) => one,
        _ => c,
    };
    c.to_lowercase()
}

/// What the index cuts in groups of three letters for a page and what follows it. Spaces are one, and a word cut by a
/// hyphen at the end of a line is there whole, then in two.
pub fn indexed(page: &str, next: &str) -> String {
    let whole: Vec<char> = page.chars().chain(next.chars()).collect();
    let mut out = String::with_capacity(whole.len() + whole.len() / 16);
    let space = |out: &mut String| {
        if !out.ends_with(' ') {
            out.push(' ');
        }
    };
    let mut i = 0;
    while let Some(&c) = whole.get(i) {
        i += 1;
        if c.is_whitespace() {
            space(&mut out);
            continue;
        }
        if !HYPHENS.contains(&c) {
            out.extend(plain(c));
            continue;
        }
        let Some(start) = line_after(&whole, i) else {
            // One that does not show is no part of its word.
            if c != SOFT {
                out.push(c);
            }
            continue;
        };
        i = start;
        let before = out[out.rfind(' ').map_or(0, |at| at + 1)..].to_string();
        let after = rest_of_word(&whole, i);
        // Whole, then in two: the end of the second is what comes next in the page.
        out.push_str(&after);
        space(&mut out);
        out.push_str(&before);
        space(&mut out);
    }
    out
}

/// Where the next line starts, if the one at `i` holds nothing more.
fn line_after(whole: &[char], i: usize) -> Option<usize> {
    let end = i + whole[i..].iter().take_while(|c| matches!(c, ' ' | '\t' | '\r')).count();
    let blank = || whole[end..].iter().take_while(|c| c.is_whitespace()).count();
    (whole.get(end) == Some(&'\n')).then(|| end + blank())
}

/// The end of the word that goes on at `i`, which may be cut again.
fn rest_of_word(whole: &[char], mut i: usize) -> String {
    let mut out = String::new();
    while let Some(&c) = whole.get(i).filter(|c| !c.is_whitespace()) {
        i += 1;
        match HYPHENS.contains(&c).then(|| line_after(whole, i)) {
            None => out.extend(plain(c)),
            Some(Some(next)) => i = next,
            Some(None) if c == SOFT => {}
            Some(None) => break,
        }
    }
    out
}

/// The groups of three letters of a search. None holds a hyphen: a page may have another there, or none.
fn query_grams(query: &str) -> Vec<String> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let text: Vec<char> = words.join(" ").chars().take(NARROWING).flat_map(plain).collect();
    let grams: BTreeSet<String> =
        text.windows(3).filter(|gram| !gram.iter().any(|c| is_hyphen(*c))).map(|gram| gram.iter().collect()).collect();
    grams.into_iter().collect()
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
            if !text.is_empty() && !text.ends_with(HYPHENS) {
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
