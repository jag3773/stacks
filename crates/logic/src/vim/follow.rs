use super::command::{Outcome, Stop};
use super::motions::Motion;
use super::read::{TextRead, rest, settle};
use super::state::{Pending, Repeat, VimState};
use super::{EditOp, KeyCode, Mode};
use std::ops::Range;

impl VimState {
    pub(super) fn displayed_line(&mut self, down: bool, text: &dyn TextRead) -> Outcome {
        if !text.lays_out() || self.pending.operator.is_some() {
            return self.motion(if down { Motion::Down } else { Motion::Up }, text);
        }
        let count = std::mem::take(&mut self.pending).total().unwrap_or(1);
        let from = self.place(text);
        let mut aim = self.aim.filter(|a| a.0 == from).map(|a| a.1);
        let mut to = from;
        for _ in 0..count {
            let Some((next, aimed)) = text.displayed(to, down, aim).filter(|next| next.0 != to) else { break };
            (to, aim) = (next, Some(aimed));
        }
        if to == from {
            return Err(Stop::Failed);
        }
        let to = if self.is_visual() { settle(text, to) } else { rest(text, to) };
        (self.aim, self.goal) = (aim.map(|aim| (to, aim)), None);
        if self.is_visual() {
            self.head = to;
            return Ok(vec![self.selection(text)]);
        }
        Ok(vec![EditOp::MoveCursor(to)])
    }

    pub fn select(&mut self, range: Range<usize>, backwards: bool, text: &dyn TextRead) {
        if range.is_empty() || self.mode == Mode::Insert {
            return;
        }
        self.reset();
        let last = settle(text, range.end - 1);
        self.mode = Mode::Visual;
        (self.anchor, self.head) = if backwards { (last, range.start) } else { (range.start, last) };
    }

    pub fn backwards(&self) -> bool {
        self.is_visual() && self.head < self.anchor
    }

    pub fn cursor_moved(&mut self) {
        if let Some(insertion) = &mut self.insertion {
            insertion.from = None;
            self.last = Some(Repeat::typing());
        }
    }

    pub fn follow(&mut self, map: impl Fn(usize) -> usize) {
        if let Some(from) = self.insertion.as_mut().and_then(|i| i.from.as_mut()) {
            *from = (map(from.0), 0);
        }
    }

    pub fn takes_text(&self) -> bool {
        self.mode == Mode::Insert || self.prompt.is_some()
    }

    pub fn held(&self) -> String {
        let mut shown = String::new();
        for key in self.held.iter().map(|held| held.key) {
            if let KeyCode::Char(c) = key.code
                && !key.ctrl
                && !key.alt
                && !key.cmd
            {
                shown.push(c);
            }
        }
        shown
    }

    pub fn forget_command(&mut self) {
        (self.pending, self.prompt) = (Pending::default(), None);
    }
}
