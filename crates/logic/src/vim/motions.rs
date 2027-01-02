use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

use super::read::{TextRead, backward, column, forward, line, line_after, line_before, lines_down, lines_up, settle};
use super::search::{Search, word_here};
use super::words;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Find {
    pub target: char,
    pub forward: bool,
    pub till: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordNext,
    WordBack,
    WordEnd,
    WordRest,
    LineStart,
    FirstMark,
    LineEnd,
    FirstLine,
    LastLine,
    Find(Find, bool),
    Pair,
    ParagraphBack,
    ParagraphNext,
    Search(Search),
    SearchWord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Span {
    Exclusive,
    Inclusive,
    Lines,
}

#[derive(Clone, Copy)]
pub(super) struct From<'a> {
    pub text: &'a dyn TextRead,
    pub at: usize,
    pub count: Option<usize>,
    pub operator: bool,
    pub past: bool,
    pub goal: Option<usize>,
}

pub(super) fn go(motion: &Motion, from: From) -> Option<(usize, Span)> {
    let From { text, at, count, .. } = from;
    let n = count.unwrap_or(1);
    let here = line(text, at);
    match motion {
        Motion::Left => (at > here.start || from.operator).then(|| (backward(text, at, n), Span::Exclusive)),
        Motion::Right => {
            let limit = if from.past { here.end } else { here.last(text) };
            (at < limit || from.operator).then(|| (forward(text, at, n, limit), Span::Exclusive))
        }
        Motion::Up | Motion::Down => {
            let there = if matches!(motion, Motion::Up) { lines_up(text, here, n) } else { lines_down(text, here, n) };
            let limit = if from.past { there.end } else { there.last(text) };
            let to = there.at_column(text, from.goal.unwrap_or_else(|| column(text, at))).min(limit);
            (there != here).then_some((to, Span::Lines))
        }
        Motion::WordNext => words::next(text, at, n, from.operator).map(|to| (to, Span::Exclusive)),
        Motion::WordBack => words::back(text, at, n, from.operator).map(|to| (to, Span::Exclusive)),
        Motion::WordEnd => words::end(text, at, n, false, from.operator).map(|to| (to, Span::Inclusive)),
        Motion::WordRest => words::end(text, at, n, true, true).map(|to| (to, Span::Inclusive)),
        Motion::LineStart => Some((here.start, Span::Exclusive)),
        Motion::FirstMark => Some((here.first_mark(text), Span::Exclusive)),
        Motion::LineEnd => {
            let there = lines_down(text, here, n - 1);
            let to = if from.past && !from.operator { there.end } else { there.last(text) };
            (n == 1 || there != here).then_some((to, Span::Inclusive))
        }
        Motion::FirstLine => Some((lines_down(text, line(text, 0), n - 1).first_mark(text), Span::Lines)),
        Motion::LastLine => {
            let there = match count {
                Some(n) => lines_down(text, line(text, 0), n - 1),
                None => line(text, text.len()),
            };
            Some((there.first_mark(text), Span::Lines))
        }
        Motion::Find(find, again) => {
            let span = if find.forward { Span::Inclusive } else { Span::Exclusive };
            find_in_line(find, *again, from).map(|to| (to, span))
        }
        Motion::Pair => match count {
            Some(n) => percent(text, n).map(|to| (to, Span::Lines)),
            None => pair(text, at).map(|to| (to, Span::Inclusive)),
        },
        Motion::ParagraphBack => paragraph_back(text, at, n).map(|to| (to, Span::Exclusive)),
        Motion::ParagraphNext => paragraph_next(text, at, n),
        Motion::Search(search) => search.find(text, at, n).map(|to| (settle(text, to), Span::Exclusive)),
        Motion::SearchWord => {
            let (start, search) = word_here(text, at)?;
            search.find(text, start, n).map(|to| (settle(text, to), Span::Exclusive))
        }
    }
}

fn find_in_line(find: &Find, again: bool, from: From) -> Option<usize> {
    let From { text, at, count, .. } = from;
    let n = count.unwrap_or(1);
    let here = line(text, at);
    let is_target = |cluster: &str| cluster == find.target.encode_utf8(&mut [0; 4]) || cluster.nfc().eq([find.target]);
    let skip = usize::from(again && find.till && n == 1);
    let body = here.body(text);
    let cells: Vec<(usize, &str)> = body.grapheme_indices(true).map(|(i, c)| (here.start + i, c)).collect();
    let cursor = cells.partition_point(|&(i, _)| i < at);
    if find.forward {
        let hits = cells.iter().enumerate().skip(cursor + 1 + skip).filter(|(_, (_, c))| is_target(c));
        let (k, _) = hits.map(|(k, _)| (k, ())).nth(n - 1)?;
        cells.get(k - usize::from(find.till)).map(|&(i, _)| i)
    } else {
        let hits = cells[..cursor].iter().enumerate().rev().skip(skip).filter(|(_, (_, c))| is_target(c));
        let (k, _) = hits.map(|(k, _)| (k, ())).nth(n - 1)?;
        cells.get(k + usize::from(find.till)).map(|&(i, _)| i)
    }
}

fn percent(text: &dyn TextRead, percent: usize) -> Option<usize> {
    if percent > 100 {
        return None;
    }
    let lines = text.slice(0..text.len()).matches('\n').count() + 1;
    let line_number = (percent * lines).div_ceil(100).max(1);
    Some(lines_down(text, line(text, 0), line_number - 1).first_mark(text))
}

const PAIRS: [(u8, u8); 3] = [(b'(', b')'), (b'[', b']'), (b'{', b'}')];

fn pair(text: &dyn TextRead, at: usize) -> Option<usize> {
    let here = line(text, at);
    let found = (at..here.end).find_map(|i| {
        let b = text.byte(i);
        PAIRS.iter().find(|p| p.0 == b || p.1 == b).map(|&p| (i, p, p.0 == b))
    });
    let (i, (open, close), opens) = found?;
    if opens { closing(text, i + 1, open, close) } else { opening(text, i, open, close) }
}

pub(super) fn closing(text: &dyn TextRead, from: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut l = line(text, from);
    let mut at = from;
    loop {
        for (i, b) in text.slice(at..l.end.max(at)).bytes().enumerate() {
            if b == open {
                depth += 1;
            } else if b == close {
                if depth == 0 {
                    return Some(at + i);
                }
                depth -= 1;
            }
        }
        l = line_after(text, l)?;
        at = l.start;
    }
}

pub(super) fn opening(text: &dyn TextRead, from: usize, open: u8, close: u8) -> Option<usize> {
    let mut depth = 0usize;
    let mut l = line(text, from);
    let mut end = from;
    loop {
        for (i, b) in text.slice(l.start..end).bytes().enumerate().rev() {
            if b == close {
                depth += 1;
            } else if b == open {
                if depth == 0 {
                    return Some(l.start + i);
                }
                depth -= 1;
            }
        }
        l = line_before(text, l)?;
        end = l.end;
    }
}

fn paragraph_back(text: &dyn TextRead, at: usize, count: usize) -> Option<usize> {
    let mut l = line(text, at);
    for left in (0..count).rev() {
        let mut crossed = false;
        loop {
            crossed |= l.start != l.end;
            match line_before(text, l) {
                Some(up) => l = up,
                None if left > 0 => return None,
                None => return Some(l.start),
            }
            if crossed && l.start == l.end {
                break;
            }
        }
    }
    Some(l.start)
}

fn paragraph_next(text: &dyn TextRead, at: usize, count: usize) -> Option<(usize, Span)> {
    let mut l = line(text, at);
    for left in (0..count).rev() {
        let mut crossed = false;
        loop {
            crossed |= l.start != l.end;
            match line_after(text, l) {
                Some(down) => l = down,
                None if left > 0 => return None,
                None => break,
            }
            if crossed && l.start == l.end {
                break;
            }
        }
    }
    match l.next {
        None if l.start != l.end => Some((l.last(text), Span::Inclusive)),
        _ => Some((l.start, Span::Exclusive)),
    }
}
