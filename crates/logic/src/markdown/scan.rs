use std::ops::Range;

use super::{
    Kind, classify,
    destination::{self, Bracketed},
    fences::{Block, blocks, quoted},
    tag::tag_len,
    wiki::wiki_len,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum What {
    Code,
    Math,
    Comment,
    Wiki,
    Link(Bracketed),
    Image(Bracketed),
    Url,
    Tag,
    Footnote { definition: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub at: Range<usize>,
    pub what: What,
}

pub(super) fn scan(text: &str) -> Vec<Found> {
    scan_around(text, &blocks(text))
}

pub(super) fn scan_line(line: &str) -> Vec<Found> {
    if line.bytes().any(|b| SPECIAL[b as usize]) { scan_around(line, &[]) } else { Vec::new() }
}

pub(super) fn scan_around(text: &str, blocks: &[Block]) -> Vec<Found> {
    let mut scanner = Scanner {
        text,
        blocks,
        block: 0,
        paragraph: 0,
        unclosed: Vec::new(),
        absent: Vec::new(),
        closed: 0,
        found: Vec::new(),
    };
    let mut at = 0;
    while at < text.len() {
        at = scanner.line(at);
    }
    scanner.found
}

const SPECIAL: [bool; 256] = {
    let mut special = [false; 256];
    let mut i = 0;
    let marks = b"\\`%$<[#h";
    while i < marks.len() {
        special[marks[i] as usize] = true;
        i += 1;
    }
    special
};

struct Scanner<'a> {
    text: &'a str,
    blocks: &'a [Block],
    block: usize,
    paragraph: usize,
    unclosed: Vec<usize>,
    absent: Vec<(&'static str, usize)>,
    closed: usize,
    found: Vec<Found>,
}

impl Scanner<'_> {
    fn line(&mut self, from: usize) -> usize {
        while self.blocks.get(self.block).is_some_and(|b| b.close.end <= from) {
            self.block += 1;
        }
        if let Some(block) = self.blocks.get(self.block).filter(|b| b.open.start <= from) {
            return block.close.end;
        }
        let start = self.text[..from].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[from..].find('\n').map_or(self.text.len(), |i| from + i);
        let done = self.span(from, start, end);
        if done > end { done } else { (end + 1).min(self.text.len()).max(from + 1) }
    }

    fn span(&mut self, from: usize, start: usize, end: usize) -> usize {
        let b = self.text.as_bytes();
        let mut i = from;
        while i < end {
            let Some(skip) = b[i..end].iter().position(|c| SPECIAL[*c as usize]) else { break };
            i += skip;
            i = match b[i] {
                b'\\' => self.escaped(i),
                b'`' => self.code(i, end),
                b'%' if b.get(i + 1) == Some(&b'%') => self.pair(i, "%%", "%%", start, end, What::Comment),
                b'<' if self.text[i..].starts_with("<!--") => self.pair(i, "<!--", "-->", start, end, What::Comment),
                b'$' if !self.in_address(i, start) => self.math(i, start, end),
                b'[' => self.bracket(i, start, end),
                b'#' => self.tag(i, start, end),
                b'h' => self.address(i, end),
                _ => i + 1,
            };
        }
        i
    }

    fn push(&mut self, at: Range<usize>, what: What) -> usize {
        let end = at.end;
        self.found.push(Found { at, what });
        end
    }

    fn escaped(&self, i: usize) -> usize {
        i + 1 + usize::from(self.text.as_bytes().get(i + 1).is_some_and(|c| c.is_ascii_punctuation()))
    }

    fn code(&mut self, i: usize, line_end: usize) -> usize {
        let marks = |at: usize| self.text[at..].bytes().take_while(|c| *c == b'`').count();
        let count = marks(i);
        let limit = self.paragraph_end(line_end);
        let mut at = i + count;
        if !self.unclosed.contains(&count) {
            while let Some(next) = self.text[at..limit].find('`').map(|n| n + at) {
                let n = marks(next);
                at = next + n;
                if n == count {
                    return self.push(i..at, What::Code);
                }
            }
            self.unclosed.push(count);
        }
        i + count
    }

    fn pair(&mut self, i: usize, open: &str, close: &'static str, start: usize, line_end: usize, what: What) -> usize {
        let mut from = i + open.len();
        let absent = self.absent.iter().find(|(mark, _)| *mark == close).map_or(0, |(_, until)| *until);
        if line_end <= absent && (absent == self.text.len() || !quoted(&self.text[start..i]).1.is_empty()) {
            return from;
        }
        if let Some(n) = self.text[from.min(line_end)..line_end].find(close) {
            return self.push(i..from + n + close.len(), what);
        }
        let alone = quoted(&self.text[start..i]).1.is_empty();
        let limit = if alone { self.text.len() } else { self.paragraph_end(line_end) };
        let mut block = self.block;
        while from < limit
            && let Some(at) = self.text[from..limit].find(close).map(|n| n + from)
        {
            while self.blocks.get(block).is_some_and(|b| b.close.end <= at) {
                block += 1;
            }
            match self.blocks.get(block).filter(|b| b.open.start <= at) {
                Some(b) => from = b.close.end,
                None => return self.push(i..at + close.len(), what),
            }
        }
        self.absent.retain(|(mark, _)| *mark != close);
        self.absent.push((close, limit));
        i + open.len()
    }

    fn math(&mut self, i: usize, start: usize, end: usize) -> usize {
        if self.text[i..].starts_with("$$") {
            return self.pair(i, "$$", "$$", start, end, What::Math);
        }
        let body = &self.text[i + 1..end];
        let Some(len) = body.find('$').filter(|len| *len > 0) else { return i + 1 };
        let blank = |c: char| c.is_whitespace();
        if body.starts_with(blank)
            || body[..len].ends_with(blank)
            || body[..len].ends_with('\\')
            || body[len + 1..].starts_with(|c: char| c.is_ascii_digit())
        {
            return i + 1;
        }
        self.push(i..i + len + 2, What::Math)
    }

    fn bracket(&mut self, i: usize, start: usize, end: usize) -> usize {
        let rest = &self.text[i..self.text.floor_char_boundary(end.min(i + 8192))];
        if rest.starts_with("[[") {
            if self.closed < i + 2 {
                self.closed = self.text[i + 2..].find("]]").map_or(self.text.len(), |n| i + 2 + n);
            }
            if self.closed >= i + rest.len() {
                return i + 1;
            }
            return match wiki_len(rest) {
                Some(len) => self.push(i..i + len, What::Wiki),
                None => i + 1,
            };
        }
        if let Some(label) = rest.strip_prefix("[^") {
            let len = label.find(|c: char| c == ']' || c == '[' || c.is_whitespace());
            if let Some(len) = len.filter(|len| *len > 0 && label[*len..].starts_with(']')) {
                let after = &label[len + 1..];
                let definition = after.starts_with(':') && quoted(&self.text[start..i]).1.is_empty();
                let end = i + len + 3 + usize::from(definition);
                return self.push(i..end, What::Footnote { definition });
            }
        }
        let image = i > start && self.text.as_bytes()[i - 1] == b'!';
        let Some((parts, len)) = destination::bracketed(rest, image) else { return i + 1 };
        let (parts, text) = (parts.clone().moved(i), i + parts.text.start..i + parts.text.end);
        if image {
            return self.push(i - 1..i + len, What::Image(parts));
        }
        self.push(i..i + len, What::Link(parts));
        let mut at = text.start;
        while let Some(open) = self.text[at..text.end].find("![").map(|n| n + at) {
            let rest = &self.text[open + 1..text.end];
            at = open + 2;
            if let Some((parts, len)) = destination::bracketed(rest, true) {
                at = self.push(open..open + 1 + len, What::Image(parts.moved(open + 1)));
            }
        }
        i + len
    }

    fn tag(&mut self, i: usize, start: usize, end: usize) -> usize {
        let before = &self.text[start..i];
        let free = match before.as_bytes().last() {
            None => true,
            Some(b'>') => quoted(before).1.is_empty(),
            Some(b'|') => before.trim_start().starts_with('|'),
            Some(c) => c.is_ascii_whitespace(),
        };
        match tag_len(&self.text[i..end]).filter(|_| free) {
            Some(len) => self.push(i..i + len, What::Tag),
            None => i + 1,
        }
    }

    fn address(&mut self, i: usize, end: usize) -> usize {
        let rest = &self.text[i..end];
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            return i + 1;
        }
        let len = rest.find(|c: char| c.is_whitespace() || matches!(c, ')' | '<' | '>')).unwrap_or(rest.len());
        const AFTER: &[char] = &['.', ',', ';', ':', '!', '?', '*', '_', '~', '\'', '"', '’', '”', '»', '…'];
        self.push(i..i + rest[..len].trim_end_matches(AFTER).len(), What::Url)
    }

    fn in_address(&self, i: usize, start: usize) -> bool {
        let before = &self.text.as_bytes()[start.max(i.saturating_sub(2048))..i];
        let word = before.iter().rposition(u8::is_ascii_whitespace).map_or(before, |n| &before[n..]);
        word.windows(3).any(|w| w == b"://")
    }

    fn paragraph_end(&mut self, line_end: usize) -> usize {
        if self.paragraph >= line_end && self.paragraph > 0 {
            return self.paragraph;
        }
        let first = self.text[..line_end].rfind('\n').map_or(0, |i| i + 1);
        let mut end = line_end;
        if !matches!(classify(&self.text[first..line_end], false).0, Kind::Heading(_) | Kind::Table) {
            let block = self.blocks.get(self.block).map_or(self.text.len(), |b| b.open.start);
            while end < block {
                let line = self.text[end + 1..].split('\n').next().unwrap_or_default();
                let inside = quoted(line).1.trim_end();
                if end + 1 >= block || inside.is_empty() || classify(inside, false).0 != Kind::Para {
                    break;
                }
                end += 1 + line.len();
            }
        }
        self.unclosed.clear();
        self.paragraph = end;
        end
    }
}
