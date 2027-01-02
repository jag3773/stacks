use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::motions::{self, From, Motion, Span};
use super::objects::{self, Object};
use super::put::{self, Register};
use super::read::{Edited, TextRead, after, forward, line, line_before, line_end, lines_down, rest};
use super::rewrite;
use super::words::class;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Operator {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
    Toggle,
    Fill(char),
}

#[derive(Clone, Debug)]
pub(super) enum Target {
    Motion(Motion),
    Object(Object, bool),
    Lines,
    Shape(Shape),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Shape {
    pub lines: bool,
    pub down: usize,
    pub width: usize,
    pub to_end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Before,
    After,
    FirstMark,
    LineEnd,
    Below,
    Above,
}

#[derive(Clone, Debug)]
pub(super) enum Change {
    Operate(Operator, Target),
    Insert(Place),
    Put { before: bool },
    PutOver { shape: Shape, keep: bool },
    Fill(char),
    Toggle,
    Join,
}

#[derive(Debug, Default)]
pub(super) struct Done {
    pub yank: Option<Register>,
    pub edit: Option<(Range<usize>, String)>,
    pub cursor: usize,
    pub insert: bool,
}

struct Region {
    start: usize,
    end: usize,
    lines: bool,
    inclusive: bool,
}

impl Region {
    fn taken(&self, text: &dyn TextRead) -> Register {
        let taken = text.slice(self.start..self.end);
        Register { text: if self.lines { taken + "\n" } else { taken }, lines: self.lines }
    }
}

pub(super) fn perform(change: &Change, from: From, register: &Register) -> Option<Done> {
    let From { text, at, count, .. } = from;
    let n = count.unwrap_or(1);
    let here = line(text, at);
    let edited = |range: Range<usize>, with: String, cursor: &dyn Fn(&dyn TextRead) -> usize| {
        let cursor = cursor(&Edited { base: text, range: range.clone(), with: &with });
        Some(Done { edit: Some((range, with)), cursor, ..Done::default() })
    };
    match change {
        Change::Operate(op, target) => {
            let (region, cursor) = region(*op, target, from)?;
            let times = if matches!(target, Target::Shape(_)) { n } else { 1 };
            Some(operate(*op, region, cursor, text, times))
        }
        Change::Insert(place) => {
            let end = line_end(text, at);
            let (edit, cursor) = match place {
                Place::Before => (None, at),
                Place::After => (None, after(text, at)),
                Place::FirstMark => {
                    let blanks = here.body(text).chars().take_while(|&c| c == ' ' || c == '\t').count();
                    (None, here.start + blanks)
                }
                Place::LineEnd => (None, here.end),
                Place::Below => (Some((here.end..here.end, end.to_string())), here.end + end.len()),
                Place::Above => (Some((here.start..here.start, end.to_string())), here.start),
            };
            Some(Done { edit, cursor, insert: true, ..Done::default() })
        }
        Change::Put { before } => put::put(register, *before, text, at, n),
        Change::PutOver { .. } if text.is_empty() => put::put(register, false, text, at, n),
        Change::PutOver { shape, keep } => {
            let (region, _) = region(Operator::Yank, &Target::Shape(*shape), from)?;
            let range = region.start..region.end;
            let done = put::replace(register, text, range, region.lines, n);
            Some(Done { yank: (!keep).then(|| region.taken(text)), ..done })
        }
        Change::Fill(c) => {
            let end = forward(text, at, n, here.end);
            if text.slice(at..end).graphemes(true).count() < n {
                return None;
            }
            let with = if *c == '\n' { line_end(text, at).to_string() } else { c.to_string().repeat(n) };
            let cursor = at + with.len() - if *c == '\n' { 0 } else { c.len_utf8() };
            edited(at..end, with, &|t| rest(t, cursor))
        }
        Change::Toggle => {
            let end = forward(text, at, n, here.end);
            let with = rewrite::toggle(&text.slice(at..end));
            let cursor = at + with.len();
            if end == at { None } else { edited(at..end, with, &|t| rest(t, cursor)) }
        }
        Change::Join => {
            here.next?;
            let (range, with, cursor) = rewrite::join(text, here, n.max(2) - 1);
            edited(range, with, &|t| rest(t, cursor))
        }
    }
}

fn region(op: Operator, target: &Target, from: From) -> Option<(Region, usize)> {
    let From { text, at, count, .. } = from;
    let here = line(text, at);
    let lines = |a: usize, b: usize| Region {
        start: line(text, a).start,
        end: line(text, b).end,
        lines: true,
        inclusive: false,
    };
    match target {
        Target::Motion(motion) => {
            let on_word = at < here.end && class(&text.slice(at..after(text, at))) != 0;
            let to_word_end = op == Operator::Change && on_word && matches!(motion, Motion::WordNext);
            let motion = if to_word_end { &Motion::WordRest } else { motion };
            let (to, span) = motions::go(motion, From { operator: true, past: true, ..from })?;
            let (start, end) = (at.min(to), at.max(to));
            let region = match span {
                Span::Lines => lines(start, end),
                Span::Inclusive => {
                    whole_lines(op, text, Region { start, end: after(text, end), lines: false, inclusive: true })
                }
                Span::Exclusive => exclusive(op, text, start, end),
            };
            Some((region, start))
        }
        Target::Object(object, around) => {
            let found = objects::find(*object, *around, text, at, count.unwrap_or(1))?;
            let region = match object {
                Object::Paragraph => lines(found.start, found.end),
                Object::Word => {
                    whole_lines(op, text, Region { start: found.start, end: found.end, lines: false, inclusive: false })
                }
                _ => exclusive(op, text, found.start, found.end),
            };
            Some((region, found.start))
        }
        Target::Lines => {
            let n = count.unwrap_or(1);
            if n > 1 && here.next.is_none() {
                return None;
            }
            Some((lines(at, lines_down(text, here, n - 1).start), at))
        }
        Target::Shape(shape) => {
            let last = lines_down(text, here, shape.down);
            if shape.lines || matches!(op, Operator::Indent | Operator::Outdent) {
                return Some((lines(at, last.start), at));
            }
            let end = match last.next {
                Some(next) if shape.to_end => next,
                _ if shape.down == 0 => forward(text, at, shape.width, here.end),
                _ => last.at_column(text, shape.width),
            };
            Some((Region { start: at, end: end.max(at), lines: false, inclusive: false }, at))
        }
    }
}

fn exclusive(op: Operator, text: &dyn TextRead, start: usize, end: usize) -> Region {
    let (first, last) = (line(text, start), line(text, end));
    if end != last.start || first == last {
        return whole_lines(op, text, Region { start, end, lines: false, inclusive: false });
    }
    let end = line_before(text, last).map_or(end, |l| l.end);
    if first.indents(text, start) {
        return Region { start: first.start, end, lines: true, inclusive: false };
    }
    whole_lines(op, text, Region { start, end, lines: false, inclusive: false })
}

fn whole_lines(op: Operator, text: &dyn TextRead, region: Region) -> Region {
    let (first, last) = (line(text, region.start), line(text, region.end));
    let blank_after = || text.slice(region.end..last.end).chars().all(|c| c == ' ' || c == '\t');
    if op == Operator::Delete && first != last && first.indents(text, region.start) && blank_after() {
        return Region { start: first.start, end: last.end, lines: true, inclusive: false };
    }
    region
}

fn operate(op: Operator, region: Region, cursor: usize, text: &dyn TextRead, times: usize) -> Done {
    let Region { start, end, lines, inclusive } = region;
    let nothing = start == end && !lines;
    let counts = match op {
        Operator::Yank => true,
        Operator::Change => !nothing || inclusive,
        _ => !nothing && !text.is_empty(),
    };
    let taken = || counts.then(|| region.taken(text));
    let (yank, range, with) = match op {
        Operator::Yank => {
            let cursor = if lines { cursor.max(start) } else { start };
            return Done { yank: taken(), cursor: rest(text, cursor), ..Done::default() };
        }
        Operator::Change => {
            return Done { yank: taken(), edit: Some((start..end, String::new())), cursor: start, insert: true };
        }
        Operator::Delete if lines => {
            let last = line(text, end);
            let range = match (last.next, line_before(text, line(text, start))) {
                (Some(next), _) => start..next,
                (None, Some(above)) => above.end..end,
                (None, None) => start..end,
            };
            (taken(), range, String::new())
        }
        Operator::Delete => (taken(), start..end, String::new()),
        Operator::Indent | Operator::Outdent => {
            let range = line(text, start).start..line(text, end).end;
            (None, range.clone(), rewrite::shift(&text.slice(range), op == Operator::Indent, times))
        }
        Operator::Toggle => (None, start..end, rewrite::toggle(&text.slice(start..end))),
        Operator::Fill(c) => (None, start..end, rewrite::fill(&text.slice(start..end), c)),
    };
    let after = Edited { base: text, range: range.clone(), with: &with };
    let by_line = matches!(op, Operator::Indent | Operator::Outdent) || op == Operator::Delete && lines;
    let cursor = if by_line {
        let at = if range.start < start && op == Operator::Delete { after.len() } else { range.start };
        line(&after, at).first_mark(&after)
    } else {
        rest(&after, start)
    };
    Done { yank, edit: Some((range, with)), cursor, insert: false }
}
