//! Visual mode: the selection, and what the keys do to it.

use super::command::{Outcome, Stop};
use super::objects::{self, Object};
use super::operators::{Change, Operator, Shape, Target};
use super::read::{TextRead, after, before, column, line, line_before, rest};
use super::state::{Pending, VimState};
use super::{EditOp, Mode};

impl VimState {
    /// The characters that change the text or the mode, over a selection.
    pub(super) fn act_visual(&mut self, c: char, operator: Option<Operator>, text: &dyn TextRead) -> Outcome {
        match c {
            'v' | 'V' => Ok(self.turn_visual(if c == 'v' { Mode::Visual } else { Mode::VisualLine }, text)),
            // The other end of the selection moves from now on.
            'o' => {
                self.pending = Pending::default();
                std::mem::swap(&mut self.anchor, &mut self.head);
                Ok(vec![self.selection(text)])
            }
            'x' => self.operator(Operator::Delete, text),
            'D' | 'C' => {
                self.mode = Mode::VisualLine;
                self.operator(if c == 'D' { Operator::Delete } else { Operator::Change }, text)
            }
            '~' => self.operator(Operator::Toggle, text),
            'J' => {
                let (at, shape) = self.shape(text);
                self.pending.count = Some(shape.down + 1);
                // On the last line there is nothing to join; the selection goes all the same.
                Ok(self.change_at(Change::Join, at, text).unwrap_or_else(|_| self.leave_visual(at, text)))
            }
            'p' | 'P' => {
                let (at, shape) = self.shape(text);
                self.change_at(Change::PutOver { shape, keep: c == 'P' }, at, text)
            }
            _ => self.operator(operator.ok_or(Stop::Unknown)?, text),
        }
    }

    /// Runs an operator over the selection.
    pub(super) fn operator(&mut self, operator: Operator, text: &dyn TextRead) -> Outcome {
        let (at, shape) = self.shape(text);
        self.change_at(Change::Operate(operator, Target::Shape(shape)), at, text)
    }

    /// The selection as an extent, and where it starts.
    fn shape(&self, text: &dyn TextRead) -> (usize, Shape) {
        let (from, to) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let last = line(text, to);
        let down = text.slice(line(text, from).start..to).matches('\n').count();
        let end = after(text, to);
        let width = column(text, end) - if down == 0 { column(text, from) } else { 0 };
        // Over whole lines, a selection made downwards leaves the cursor at the start of the first.
        let upwards = line(text, self.head).start < line(text, self.anchor).start;
        let from = if self.mode == Mode::VisualLine && !upwards { line(text, from).start } else { from };
        (from, Shape { lines: self.mode == Mode::VisualLine, down, width, to_end: to == last.end })
    }

    /// The range to paint.
    pub(super) fn selection(&self, text: &dyn TextRead) -> EditOp {
        let (from, to) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let last = line(text, to);
        EditOp::Select(match self.mode {
            Mode::VisualLine => line(text, from).start..last.end,
            _ if to == last.end => from..last.next.unwrap_or(last.end),
            _ => from..after(text, to),
        })
    }

    /// `v` and `V`: into visual mode, from one kind to the other, or out of it.
    pub(super) fn turn_visual(&mut self, mode: Mode, text: &dyn TextRead) -> Vec<EditOp> {
        self.pending = Pending::default();
        let at = self.place(text);
        if self.mode == mode {
            return self.leave_visual(at, text);
        }
        if !self.is_visual() {
            (self.anchor, self.head) = (at, at);
        }
        self.mode = mode;
        vec![EditOp::SetMode(mode), self.selection(text)]
    }

    pub(super) fn leave_visual(&mut self, at: usize, text: &dyn TextRead) -> Vec<EditOp> {
        self.mode = Mode::Normal;
        vec![EditOp::MoveCursor(rest(text, at)), EditOp::SetMode(Mode::Normal)]
    }

    pub(super) fn object(&mut self, object: Object, around: bool, text: &dyn TextRead) -> Outcome {
        if let Some((operator, _)) = self.pending.operator {
            return self.change(Change::Operate(operator, Target::Object(object, around)), text);
        }
        let count = std::mem::take(&mut self.pending).total().unwrap_or(1);
        let at = self.place(text);
        let (lo, hi) = (self.anchor.min(at), self.anchor.max(at));
        let find = |at| objects::find(object, around, text, at, count);
        let found = match object {
            Object::Paragraph => return self.select_paragraph(around, count, text),
            _ if lo == hi => find(at),
            // The next word joins the selection.
            // ponytail: Vim also grows a selection backwards by words. Here `aw` does nothing then.
            Object::Word if at == lo => None,
            Object::Word => {
                let here = line(text, at);
                let next = Some(after(text, at)).filter(|&next| next < here.end).or(here.next);
                next.and_then(find).map(|f| objects::Found { start: lo, ..f })
            }
            Object::Brackets(open, close) => objects::wider(text, (lo, hi), (open, close), around, count)
                .map(|(start, end)| objects::Found { start, end, lines: false }),
            Object::Quotes(_) => find(at),
        };
        let found = found.filter(|f| f.end > f.start).ok_or(Stop::Failed)?;
        let last = line(text, found.end);
        // An end at the start of a line is the line break before it.
        let head = if found.end == last.start && found.start < last.start && object != Object::Word {
            line_before(text, last).map_or(found.end, |l| l.end)
        } else {
            before(text, found.end)
        };
        self.anchor = found.start;
        Ok(self.reselect(Mode::Visual, head, text))
    }

    /// `ip` and `ap`: the lines of the paragraph; over several lines, or a line that has it all, the next ones too.
    fn select_paragraph(&mut self, around: bool, count: usize, text: &dyn TextRead) -> Outcome {
        let (at, here, other) = (self.head, line(text, self.head), line(text, self.anchor));
        let found = objects::find(Object::Paragraph, around, text, at, count);
        let starts = || found.is_some_and(|f| line(text, f.start) == here);
        if here != other || self.mode == Mode::VisualLine && starts() {
            let head = objects::next_paragraph(text, at, here.start < other.start, around, count);
            let head = head.ok_or(Stop::Failed)?;
            return Ok(self.reselect(self.mode, head, text));
        }
        let found = found.ok_or(Stop::Failed)?;
        if line(text, found.start) != other {
            self.anchor = found.start;
        }
        Ok(self.reselect(Mode::VisualLine, line(text, found.end).start, text))
    }

    fn reselect(&mut self, mode: Mode, head: usize, text: &dyn TextRead) -> Vec<EditOp> {
        (self.head, self.goal) = (head, None);
        let turned = (mode != self.mode).then_some(EditOp::SetMode(mode));
        self.mode = mode;
        turned.into_iter().chain([self.selection(text)]).collect()
    }
}
