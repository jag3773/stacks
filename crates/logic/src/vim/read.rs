use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

pub trait TextRead {
    fn len(&self) -> usize;
    fn slice(&self, range: Range<usize>) -> String;
    fn cursor(&self) -> usize;
    fn byte(&self, at: usize) -> u8;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn line_start(&self, at: usize) -> usize {
        (0..at).rev().find(|&i| self.byte(i) == b'\n').map_or(0, |i| i + 1)
    }

    fn line_break(&self, at: usize) -> usize {
        (at..self.len()).find(|&i| self.byte(i) == b'\n').unwrap_or(self.len())
    }

    fn lays_out(&self) -> bool {
        false
    }

    fn displayed(&self, _at: usize, _down: bool, _aim: Option<usize>) -> Option<(usize, usize)> {
        None
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StrText<'a> {
    pub text: &'a str,
    pub cursor: usize,
}

impl TextRead for StrText<'_> {
    fn len(&self) -> usize {
        self.text.len()
    }

    fn slice(&self, range: Range<usize>) -> String {
        self.text.get(range).unwrap_or_default().to_string()
    }

    fn cursor(&self) -> usize {
        self.cursor
    }

    fn byte(&self, at: usize) -> u8 {
        self.text.as_bytes()[at]
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_break(&self, at: usize) -> usize {
        self.text[at..].find('\n').map_or(self.text.len(), |i| at + i)
    }
}

pub(super) struct Edited<'a> {
    pub base: &'a dyn TextRead,
    pub range: Range<usize>,
    pub with: &'a str,
}

impl TextRead for Edited<'_> {
    fn len(&self) -> usize {
        self.base.len() - self.range.len() + self.with.len()
    }

    fn slice(&self, r: Range<usize>) -> String {
        let (from, to) = (self.range.start, self.range.start + self.with.len());
        let mut out = String::new();
        if r.start < from {
            out += &self.base.slice(r.start..r.end.min(from));
        }
        out += self.with.get(r.start.clamp(from, to) - from..r.end.clamp(from, to) - from).unwrap_or_default();
        if r.end > to {
            let old = |at: usize| at - to + self.range.end;
            out += &self.base.slice(old(r.start.max(to))..old(r.end));
        }
        out
    }

    fn cursor(&self) -> usize {
        self.base.cursor()
    }

    fn byte(&self, at: usize) -> u8 {
        let to = self.range.start + self.with.len();
        if at < self.range.start {
            self.base.byte(at)
        } else if at < to {
            self.with.as_bytes()[at - self.range.start]
        } else {
            self.base.byte(at - to + self.range.end)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Line {
    pub start: usize,
    pub end: usize,
    pub next: Option<usize>,
}

pub(super) fn line(text: &dyn TextRead, at: usize) -> Line {
    let (start, stop) = (text.line_start(at), text.line_break(at));
    let next = (stop < text.len()).then_some(stop + 1);
    let end = if next.is_some() && stop > start && text.byte(stop - 1) == b'\r' { stop - 1 } else { stop };
    Line { start, end, next }
}

pub(super) fn line_before(text: &dyn TextRead, l: Line) -> Option<Line> {
    (l.start > 0).then(|| line(text, l.start - 1))
}

pub(super) fn line_after(text: &dyn TextRead, l: Line) -> Option<Line> {
    l.next.map(|at| line(text, at))
}

pub(super) fn lines_down(text: &dyn TextRead, l: Line, n: usize) -> Line {
    std::iter::successors(Some(l), |&l| line_after(text, l)).take(n.saturating_add(1)).last().unwrap_or(l)
}

pub(super) fn lines_up(text: &dyn TextRead, l: Line, n: usize) -> Line {
    std::iter::successors(Some(l), |&l| line_before(text, l)).take(n.saturating_add(1)).last().unwrap_or(l)
}

pub(super) fn line_end(text: &dyn TextRead, at: usize) -> &'static str {
    let here = line(text, at);
    let ended = if here.next.is_some() { Some(here) } else { line_before(text, here) };
    if ended.is_some_and(|l| l.next == Some(l.end + 2)) { "\r\n" } else { "\n" }
}

pub(super) fn ending(written: &str, end: &str) -> String {
    let plain = written.replace("\r\n", "\n");
    if end == "\n" { plain } else { plain.replace('\n', end) }
}

impl Line {
    pub fn body(&self, text: &dyn TextRead) -> String {
        text.slice(self.start..self.end)
    }

    pub fn first_mark(&self, text: &dyn TextRead) -> usize {
        let body = self.body(text);
        let mark = self.start + body.len() - body.trim_start_matches([' ', '\t']).len();
        if mark == self.end { self.last(text) } else { mark }
    }

    pub fn last(&self, text: &dyn TextRead) -> usize {
        before(text, self.end)
    }

    pub fn indents(&self, text: &dyn TextRead, at: usize) -> bool {
        text.slice(self.start..at).chars().all(|c| c == ' ' || c == '\t')
    }

    pub fn at_column(&self, text: &dyn TextRead, column: usize) -> usize {
        forward(text, self.start, column, self.end)
    }
}

pub(super) fn column(text: &dyn TextRead, at: usize) -> usize {
    text.slice(text.line_start(at)..at).graphemes(true).count()
}

pub(super) fn forward(text: &dyn TextRead, at: usize, n: usize, limit: usize) -> usize {
    at + text.slice(at..limit.max(at)).graphemes(true).take(n).map(str::len).sum::<usize>()
}

pub(super) fn backward(text: &dyn TextRead, at: usize, n: usize) -> usize {
    at - text.slice(text.line_start(at)..at).graphemes(true).rev().take(n).map(str::len).sum::<usize>()
}

pub(super) fn after(text: &dyn TextRead, at: usize) -> usize {
    forward(text, at, 1, line(text, at).end)
}

pub(super) fn before(text: &dyn TextRead, at: usize) -> usize {
    backward(text, at, 1)
}

pub(super) fn settle(text: &dyn TextRead, at: usize) -> usize {
    let mut at = at.min(text.len());
    while at > 0 && at < text.len() && text.byte(at) & 0xC0 == 0x80 {
        at -= 1;
    }
    let l = line(text, at);
    if at >= l.end {
        return l.end;
    }
    let body = l.body(text);
    let within = at - l.start;
    l.start + body.grapheme_indices(true).map(|(i, _)| i).take_while(|&i| i <= within).last().unwrap_or(0)
}

pub fn rest(text: &dyn TextRead, at: usize) -> usize {
    let at = settle(text, at);
    let l = line(text, at);
    if at >= l.end { l.last(text) } else { at }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Plain(&'static str);

    impl TextRead for Plain {
        fn len(&self) -> usize {
            self.0.len()
        }
        fn slice(&self, range: Range<usize>) -> String {
            self.0[range].to_string()
        }
        fn cursor(&self) -> usize {
            0
        }
        fn byte(&self, at: usize) -> u8 {
            self.0.as_bytes()[at]
        }
    }

    #[test]
    fn the_default_line_search_agrees_with_the_fast_one() {
        let text = "a\n\r\ncafé 👨‍👩‍👧\r\n\nend";
        let fast = StrText { text, cursor: 0 };
        for at in (0..=text.len()).filter(|&i| text.is_char_boundary(i)) {
            assert_eq!(line(&Plain(text), at), line(&fast, at), "at {at}");
        }
    }

    #[test]
    fn an_edited_text_reads_like_the_text_after_the_edit() {
        let base = StrText { text: "on four\nthree", cursor: 0 };
        let edited = Edited { base: &base, range: 3..8, with: "é\n" };
        let whole = "on é\nthree";
        assert_eq!(edited.len(), whole.len());
        let cuts: Vec<usize> = (0..=whole.len()).filter(|&i| whole.is_char_boundary(i)).collect();
        for &a in &cuts {
            for &b in cuts.iter().filter(|&&b| b >= a) {
                assert_eq!(edited.slice(a..b), whole[a..b], "{a}..{b}");
            }
        }
        assert!((0..whole.len()).all(|i| edited.byte(i) == whole.as_bytes()[i]));
    }

    #[test]
    fn any_offset_settles_on_a_character() {
        let text = "é👨‍👩‍👧\r\nx";
        let t = StrText { text, cursor: 0 };
        for at in 0..text.len() + 5 {
            let s = settle(&t, at);
            assert!(text.is_char_boundary(s) && s <= text.len());
        }
        assert_eq!(settle(&t, 7), 2);
        assert_eq!(rest(&t, 20), 2);
        assert_eq!(rest(&t, text.len()), text.len() - 1);
    }
}
