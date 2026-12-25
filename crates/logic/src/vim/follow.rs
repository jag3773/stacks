//! What the editor does by itself and Vim must know, and the moves by displayed line, which only it can measure.

use super::command::{Outcome, Stop};
use super::motions::Motion;
use super::read::{TextRead, rest, settle};
use super::state::{Pending, Repeat, VimState};
use super::{EditOp, KeyCode, Mode};
use std::ops::Range;

impl VimState {
    /// `gj` and `gk`. After an operator they take whole lines, as `j` and `k` do.
    // ponytail: Vim takes the characters up to the displayed line there. `noremap j gj` would then break `dj`.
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

    /// The user selected `range` by other means than Vim, `backwards` when the end that moves is its start: visual
    /// mode, as if by `v`.
    pub fn select(&mut self, range: Range<usize>, backwards: bool, text: &dyn TextRead) {
        if range.is_empty() || self.mode == Mode::Insert {
            return;
        }
        self.reset();
        let last = settle(text, range.end - 1);
        self.mode = Mode::Visual;
        (self.anchor, self.head) = if backwards { (last, range.start) } else { (range.start, last) };
    }

    /// The selection was made towards the start of the text.
    pub fn backwards(&self) -> bool {
        self.is_visual() && self.head < self.anchor
    }

    /// The cursor went elsewhere, or the text changed, during an insertion: what is typed next is a new one.
    pub fn cursor_moved(&mut self) {
        if let Some(insertion) = &mut self.insertion {
            insertion.from = None;
            self.last = Some(Repeat::typing());
        }
    }

    /// The editor rewrote the text around the insertion (the columns of a table): `map` says where a place went.
    pub fn follow(&mut self, map: impl Fn(usize) -> usize) {
        // The length no longer tells what was typed: it is not looked at.
        if let Some(from) = self.insertion.as_mut().and_then(|i| i.from.as_mut()) {
            *from = (map(from.0), 0);
        }
    }

    /// A character typed now is not a command: insert mode, or the line after `:`, `/` or `?`.
    pub fn takes_text(&self) -> bool {
        self.mode == Mode::Insert || self.prompt.is_some()
    }

    /// The keys held by the start of a mapping, to show.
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

    /// Forgets the command being typed, not the mode.
    pub fn forget_command(&mut self) {
        (self.pending, self.prompt) = (Pending::default(), None);
    }
}
