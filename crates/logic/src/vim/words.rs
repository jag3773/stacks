//! Words: what one is, and `w`, `b`, `e` from word to word over the line breaks. Follows Vim's own walk.

use unicode_segmentation::UnicodeSegmentation;

use super::read::{Line, TextRead, line, line_after, line_before};

/// The kind of a character: words are runs of one kind. 0 is blank (and the end of a line), 1 punctuation,
/// 2 letters and digits; scripts written without spaces and emoji have their own kinds, as in Vim.
pub(super) fn class(cluster: &str) -> u32 {
    match cluster.chars().next() {
        None | Some(' ' | '\t' | '\r' | '\n' | '\u{a0}' | '\u{3000}') => 0,
        Some('\u{3040}'..='\u{309f}') => 0x3040,
        Some('\u{30a0}'..='\u{30ff}') => 0x30a0,
        Some('\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}') => 0x4e00,
        Some('\u{ac00}'..='\u{d7a3}') => 0xac00,
        Some('\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}') => 3,
        Some(c) if c == '_' || c.is_alphanumeric() => 2,
        Some(_) => 1,
    }
}

/// How a step went.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Inside,
    /// Onto the end of the line, or over it.
    LineEnd,
    Blocked,
}

/// A place that moves one character at a time, holding the text of its line.
struct Walk<'a> {
    text: &'a dyn TextRead,
    line: Line,
    body: String,
    at: usize,
}

impl<'a> Walk<'a> {
    fn new(text: &'a dyn TextRead, at: usize) -> Walk<'a> {
        let line = line(text, at);
        Walk { text, line, body: line.body(text), at: at.min(line.end) }
    }

    fn go_to(&mut self, line: Line, at: usize) {
        (self.body, self.line, self.at) = (line.body(self.text), line, at);
    }

    fn class(&self) -> u32 {
        class(self.body[self.at - self.line.start..].graphemes(true).next().unwrap_or_default())
    }

    fn on_empty_line(&self) -> bool {
        self.body.is_empty()
    }

    fn inc(&mut self) -> Step {
        if let Some(c) = self.body[self.at - self.line.start..].graphemes(true).next() {
            self.at += c.len();
            return if self.at == self.line.end { Step::LineEnd } else { Step::Inside };
        }
        let Some(next) = line_after(self.text, self.line) else { return Step::Blocked };
        self.go_to(next, next.start);
        Step::LineEnd
    }

    fn dec(&mut self) -> Step {
        if let Some(c) = self.body[..self.at - self.line.start].graphemes(true).next_back() {
            self.at -= c.len();
            return Step::Inside;
        }
        let Some(before) = line_before(self.text, self.line) else { return Step::Blocked };
        self.go_to(before, before.end);
        Step::LineEnd
    }

    /// Leaves the run of `class` forward; false at the end of the text.
    fn leave(&mut self, class: u32) -> bool {
        while self.class() == class {
            if self.inc() == Step::Blocked {
                return false;
            }
        }
        true
    }
}

impl Walk<'_> {
    /// Over the blanks of the line; with `on`, over the line breaks too, up to a word or an empty line. False when
    /// there is none.
    fn skip_blanks(&mut self, on: bool) -> bool {
        let start = self.at;
        while self.class() == 0 && (on || self.at < self.line.end) && !(self.on_empty_line() && self.at > start) {
            if self.inc() == Step::Blocked {
                return false;
            }
        }
        true
    }
}

/// `w`. For an operator, the last word stops at the end of its line.
pub(super) fn next(text: &dyn TextRead, at: usize, count: usize, operator: bool) -> Option<usize> {
    let mut w = Walk::new(text, at);
    for left in (0..count).rev() {
        let stops = operator && left == 0;
        let class = w.class();
        let last_line = w.line.next.is_none();
        match w.inc() {
            Step::Blocked => return (w.at != at || operator).then_some(w.at),
            Step::LineEnd if last_line || stops => return Some(w.at),
            _ => {}
        }
        while class != 0 && w.class() == class {
            match w.inc() {
                Step::Blocked => return Some(w.at),
                Step::LineEnd if stops => return Some(w.at),
                _ => {}
            }
        }
        while w.class() == 0 && !w.on_empty_line() {
            let last_line = w.line.next.is_none();
            match w.inc() {
                Step::Blocked => return Some(w.at),
                Step::LineEnd if last_line || stops => return Some(w.at),
                _ => {}
            }
        }
    }
    Some(w.at)
}

/// `b`. An operator does not run when words are missing.
pub(super) fn back(text: &dyn TextRead, at: usize, count: usize, operator: bool) -> Option<usize> {
    let mut w = Walk::new(text, at);
    'words: for _ in 0..count {
        if w.dec() == Step::Blocked {
            return (w.at != at && !operator).then_some(w.at);
        }
        while w.class() == 0 {
            if w.on_empty_line() {
                continue 'words;
            }
            if w.dec() == Step::Blocked {
                break 'words;
            }
        }
        let class = w.class();
        while w.class() == class {
            if w.dec() == Step::Blocked {
                break 'words;
            }
        }
        w.inc();
    }
    (w.at != at).then_some(w.at)
}

/// `e`. With `stay`, a word that ends under the cursor counts: `cw` changes no more than that word.
pub(super) fn end(text: &dyn TextRead, at: usize, count: usize, stay: bool, operator: bool) -> Option<usize> {
    let mut w = Walk::new(text, at);
    for turn in 0..count {
        let class = w.class();
        if w.inc() == Step::Blocked {
            break;
        }
        if class != 0 && w.class() == class {
            if !w.leave(class) {
                break;
            }
        } else if class == 0 || turn > 0 || !stay {
            if !w.leave(0) {
                break;
            }
            let class = w.class();
            if !w.leave(class) {
                break;
            }
        }
        w.dec();
    }
    (operator || w.at != at).then_some(w.at)
}

/// `iw` and `aw`: from the first character to after the last. Blanks between words count as words for `iw`; `aw`
/// takes the blanks after the word, or before it when there are none after.
pub(super) fn object(text: &dyn TextRead, at: usize, around: bool, count: usize) -> Option<(usize, usize)> {
    let mut w = Walk::new(text, at);
    let kind = w.class();
    while w.at > w.line.start {
        w.dec();
        if w.class() != kind {
            w.inc();
            break;
        }
    }
    let start = w.at;
    for turn in 0..count {
        if turn > 0 && w.at == w.line.end && w.inc() == Step::Blocked {
            return None;
        }
        let blank = w.class() == 0;
        if !around || kind == 0 || !blank {
            // A run of blanks, then for `aw` the word after it; or a word.
            if blank && !w.skip_blanks(around) {
                return None;
            }
            if !blank || around {
                let class = w.class();
                while w.class() == class && w.at < w.line.end {
                    w.inc();
                }
            }
        }
        if around && kind != 0 {
            w.skip_blanks(false);
        }
    }
    let end = w.at;
    // The last word of a line has no blank after it: the ones before go, unless they are the indent.
    if around && kind != 0 && w.dec() == Step::Inside && w.class() != 0 {
        let mut w = Walk::new(text, start);
        while w.at > w.line.start {
            w.dec();
            if w.class() != 0 {
                w.inc();
                return Some((w.at, end));
            }
        }
    }
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_of_characters() {
        for (cluster, kind) in [("", 0), ("\t", 0), ("a", 2), ("é", 2), ("e\u{301}", 2), ("_", 2), ("7", 2)] {
            assert_eq!(class(cluster), kind, "{cluster:?}");
        }
        assert_eq!((class("."), class("«"), class("👨‍👩‍👧"), class("☕")), (1, 1, 3, 3));
        assert_ne!(class("漢"), class("か"));
        assert_ne!(class("か"), class("カ"));
    }
}
