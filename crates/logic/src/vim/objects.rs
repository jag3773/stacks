//! Text objects: the word, quotes, brackets or paragraph around the cursor.

use super::motions::{closing, opening};
use super::read::{Line, TextRead, after, line, line_after, line_before};
use super::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Object {
    Word,
    Quotes(u8),
    Brackets(u8, u8),
    Paragraph,
}

impl Object {
    /// The object a character names after `i` or `a`.
    pub fn named(c: char) -> Option<Object> {
        Some(match c {
            'w' => Object::Word,
            '"' => Object::Quotes(b'"'),
            '\'' => Object::Quotes(b'\''),
            '(' | ')' => Object::Brackets(b'(', b')'),
            '[' | ']' => Object::Brackets(b'[', b']'),
            '{' | '}' => Object::Brackets(b'{', b'}'),
            'p' => Object::Paragraph,
            _ => return None,
        })
    }
}

/// The text of an object, end excluded. With `lines`, it is the whole lines from `start` to `end`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub start: usize,
    pub end: usize,
    pub lines: bool,
}

/// The object at `at`; `around` takes the blanks or marks beside it too (`a` rather than `i`).
pub(super) fn find(object: Object, around: bool, text: &dyn TextRead, at: usize, count: usize) -> Option<Found> {
    let (start, end) = match object {
        Object::Word => words::object(text, at, around, count)?,
        Object::Quotes(mark) => quotes(text, at, mark, around, count)?,
        Object::Brackets(open, close) => {
            let outer = enclosing(text, at, open, close, count)?;
            if around { (outer.0, outer.1 + 1) } else { inside(text, outer) }
        }
        Object::Paragraph => paragraph(text, at, around, count)?,
    };
    Some(Found { start, end, lines: object == Object::Paragraph })
}

fn quotes(text: &dyn TextRead, at: usize, mark: u8, around: bool, count: usize) -> Option<(usize, usize)> {
    let here = line(text, at);
    let body = here.body(text).into_bytes();
    let cursor = at - here.start;
    let opens = |from: usize| (from..body.len()).find(|&i| body[i] == mark);
    // A mark after a backslash does not close.
    let closes = |from: usize| {
        let mut i = from;
        while i < body.len() && body[i] != mark {
            i += if body[i] == b'\\' { 2 } else { 1 };
        }
        (i < body.len()).then_some(i)
    };
    let (mut start, mut end);
    if body.get(cursor) == Some(&mark) {
        // On a mark: the pairs from the start of the line say whether it opens or closes.
        start = opens(0)?;
        end = closes(start + 1)?;
        while end < cursor {
            start = opens(end + 1).filter(|&s| s <= cursor)?;
            end = closes(start + 1)?;
        }
    } else {
        let escaped = |i: usize| body[..i].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1;
        let before = (0..cursor).rev().find(|&i| body[i] == mark && !escaped(i));
        start = before.or_else(|| opens(cursor))?;
        end = closes(start + 1)?;
    }
    let blank = |i: usize| matches!(body.get(i), Some(b' ' | b'\t'));
    if around {
        end += 1;
        if blank(end) {
            end = (end..body.len()).find(|&i| !blank(i)).unwrap_or(body.len());
        } else {
            start = (0..start).rev().find(|&i| !blank(i)).map_or(0, |i| i + 1);
        }
    } else if count > 1 {
        end += 1;
    } else {
        start += 1;
    }
    Some((here.start + start, here.start + end))
}

/// The brackets around `at`, `count` levels out. Outside of any, the next ones: `ci(` may come from before them.
pub(super) fn enclosing(text: &dyn TextRead, at: usize, open: u8, close: u8, count: usize) -> Option<(usize, usize)> {
    let on_open = at < text.len() && text.byte(at) == open;
    let around = if on_open { Some(at) } else { opening(text, at, open, close) };
    // Ahead, the first `open` that answers no `close` on the way, hence the swapped marks.
    let mut start = around.or_else(|| closing(text, after(text, at), close, open))?;
    for _ in 1..count {
        start = opening(text, start, open, close)?;
    }
    Some((start, closing(text, start + 1, open, close)?))
}

/// The same over a selection from `lo` to `hi`: brackets that hold more than it does.
pub(super) fn wider(
    text: &dyn TextRead,
    (lo, hi): (usize, usize),
    (open, close): (u8, u8),
    around: bool,
    count: usize,
) -> Option<(usize, usize)> {
    let mut start = opening(text, lo, open, close).or_else(|| closing(text, after(text, lo), close, open))?;
    for _ in 1..count {
        start = opening(text, start, open, close)?;
    }
    let mut outer = (start, closing(text, start + 1, open, close)?);
    if around {
        return Some((outer.0, outer.1 + 1));
    }
    let within = |(start, end): (usize, usize)| start >= lo && end <= hi + 1;
    if within(inside(text, outer)) {
        let start = opening(text, outer.0, open, close)?;
        outer = (start, closing(text, start + 1, open, close)?);
    }
    Some(inside(text, outer))
}

/// The line `count` paragraphs or gaps further than `from`, for a selection that grows; `up` when it grows up.
pub(super) fn next_paragraph(text: &dyn TextRead, from: usize, up: bool, around: bool, count: usize) -> Option<usize> {
    let step = |l| if up { line_before(text, l) } else { line_after(text, l) };
    let mut l = line(text, from);
    for _ in 0..count {
        l = step(l)?;
        for part in 0..if around { 2 } else { 1 } {
            if part > 0 {
                let Some(next) = step(l) else { break };
                l = next;
            }
            let kind = is_blank(text, l);
            while let Some(next) = step(l).filter(|&n| is_blank(text, n) == kind) {
                l = next;
            }
        }
    }
    Some(l.start)
}

/// Inside the brackets. When they stand on lines of their own, whole lines are inside.
pub(super) fn inside(text: &dyn TextRead, (open, close): (usize, usize)) -> (usize, usize) {
    let (first, last) = (line(text, open), line(text, close));
    let start = first.next.filter(|_| open + 1 >= first.end).unwrap_or(open + 1);
    let end = if last.start > open && last.indents(text, close) { last.start } else { close };
    (start, end.max(start))
}

/// The lines of the paragraph, or the blank ones between two; `around` takes both.
fn paragraph(text: &dyn TextRead, at: usize, around: bool, count: usize) -> Option<(usize, usize)> {
    let mut first = line(text, at);
    let blank = |l| is_blank(text, l);
    let from_blank = blank(first);
    let mut last = first;
    while let Some(up) = line_before(text, first).filter(|&l| blank(l) == from_blank) {
        first = up;
    }
    while let Some(down) = line_after(text, last).filter(|&l| blank(l) == from_blank) {
        last = down;
    }
    let parts = if around { 2 * count } else { count };
    for part in 1..parts {
        match line_after(text, last) {
            Some(down) => last = line(text, next_paragraph(text, last.start, false, false, 1).unwrap_or(down.start)),
            // Only the blank lines after the last paragraph may be missing.
            None if around && part == parts - 1 && !from_blank => break,
            None => return None,
        }
    }
    if around && !from_blank && !blank(last) {
        while let Some(up) = line_before(text, first).filter(|&l| blank(l)) {
            first = up;
        }
    }
    Some((first.start, last.end))
}

fn is_blank(text: &dyn TextRead, l: Line) -> bool {
    l.indents(text, l.end)
}
