//! Insert mode: what was typed there, the counts of `3i` and `3o`, and `.`, which types it again.

use super::command::{Outcome, Stop};
use super::operators::{Change, Done, Place, perform};
use super::put::copies;
use super::read::{Edited, TextRead, before, line_end, rest, settle};
use super::state::{Insertion, Repeat, VimState};
use super::{EditOp, Key, KeyCode, Mode};

impl VimState {
    /// Tells the editor the outcome of a command, and goes to the mode it leads to.
    pub(super) fn apply(&mut self, done: Done, clipboard: bool, text: &dyn TextRead) -> Vec<EditOp> {
        let mut ops = Vec::new();
        self.goal = None;
        // Taking nothing empties the register, as in Vim, but not the system clipboard.
        if let Some(taken) = done.yank
            && self.keep(&taken, clipboard)
        {
            ops.push(EditOp::Yank { text: taken.text, linewise: taken.lines });
        }
        let mut len = text.len();
        if let Some((range, with)) = done.edit.filter(|(range, with)| !range.is_empty() || !with.is_empty()) {
            len = len - range.len() + with.len();
            ops.push(EditOp::Replace { range, with });
        }
        ops.push(EditOp::MoveCursor(done.cursor));
        let mode = if done.insert { Mode::Insert } else { Mode::Normal };
        if done.insert {
            self.insertion = Some(Insertion { from: Some((done.cursor, len)) });
        }
        if mode != self.mode {
            self.mode = mode;
            ops.push(EditOp::SetMode(mode));
        }
        ops
    }

    /// A key of insert mode. The editor types it, unless it came from a mapping or another key follows it in the
    /// same call (`last` is false then): the state could not read its effect in time.
    pub(super) fn insert_key(&mut self, key: &Key, last: bool, text: &dyn TextRead) -> Outcome {
        let at = settle(text, text.cursor());
        if key.code == KeyCode::Escape && !key.cmd && !key.ctrl && !key.alt {
            return Ok(self.leave_insert(at, text));
        }
        let moves = !matches!(
            key.code,
            KeyCode::Char(_) | KeyCode::Enter | KeyCode::Tab | KeyCode::Backspace | KeyCode::Delete | KeyCode::Escape
        );
        self.follow_typing(at, text);
        if moves && let Some(insertion) = &mut self.insertion {
            insertion.from = None;
            // From here on it is a new insertion, as in Vim: neither the count nor the change before it counts.
            self.last = Some(Repeat::typing());
        }
        let plain = !key.ctrl && !key.cmd && !key.alt;
        let typed = match key.code {
            KeyCode::Char(c) => c.to_string(),
            KeyCode::Enter => "\n".to_string(),
            KeyCode::Tab => "\t".to_string(),
            KeyCode::Backspace => String::new(),
            _ => return Ok(vec![EditOp::Pass(*key)]),
        };
        if last || !plain {
            return Ok(vec![EditOp::Pass(*key)]);
        }
        let start = if key.code != KeyCode::Backspace {
            at
        } else if before(text, at) < at {
            before(text, at)
        } else {
            settle(text, at.saturating_sub(1))
        };
        let cursor = start + typed.len();
        Ok(vec![EditOp::Replace { range: start..at, with: typed }, EditOp::MoveCursor(cursor)])
    }

    /// Keeps the start of the insertion right when the cursor went back before it, or was moved.
    fn follow_typing(&mut self, at: usize, text: &dyn TextRead) {
        if let Some(insertion) = &mut self.insertion
            && insertion.from.is_none_or(|(from, _)| at < from)
        {
            insertion.from = Some((at, text.len()));
        }
    }

    fn leave_insert(&mut self, at: usize, text: &dyn TextRead) -> Vec<EditOp> {
        let typed = match self.insertion.take().and_then(|i| i.from) {
            // A click may have put the cursor elsewhere: only text that made the note longer was typed.
            Some((from, len)) if at > from && text.len() >= len + (at - from) => text.slice(settle(text, from)..at),
            _ => String::new(),
        };
        self.mode = Mode::Normal;
        self.goal = None;
        let mut ops = Vec::new();
        let mut cursor = before(text, at);
        if let Some(last) = &mut self.last {
            last.inserted = typed.clone();
            if let (Change::Insert(place), Some(count @ 2..)) = (&last.change, last.count) {
                let more = match place {
                    Place::Below | Place::Above => copies(&format!("{}{typed}", line_end(text, at)), count - 1),
                    _ => copies(&typed, count - 1),
                };
                if !more.is_empty() {
                    cursor = before(&Edited { base: text, range: at..at, with: &more }, at + more.len());
                    ops.push(EditOp::Replace { range: at..at, with: more });
                }
            }
        }
        ops.extend([EditOp::MoveCursor(cursor), EditOp::SetMode(Mode::Normal)]);
        ops
    }

    /// `.`: the last change again, with the text it inserted, all in one replacement.
    pub(super) fn repeat(&mut self, text: &dyn TextRead) -> Outcome {
        let pending = std::mem::take(&mut self.pending);
        let mut last = self.last.clone().ok_or(Stop::Failed)?;
        last.count = pending.total().or(last.count);
        let at = self.place(text);
        let register = self.read_register(last.clipboard);
        let mut done = perform(&last.change, self.from(text, at, last.count), register).ok_or(Stop::Failed)?;
        if done.insert {
            let count = last.count.unwrap_or(1);
            let typed = match last.change {
                Change::Insert(Place::Below | Place::Above) => {
                    last.inserted.clone() + &copies(&format!("{}{}", line_end(text, at), last.inserted), count - 1)
                }
                Change::Insert(_) => copies(&last.inserted, count),
                _ => last.inserted.clone(),
            };
            let (range, mut with) = done.edit.take().unwrap_or((done.cursor..done.cursor, String::new()));
            with.insert_str(done.cursor - range.start, &typed);
            let edited = Edited { base: text, range: range.clone(), with: &with };
            let end = done.cursor + typed.len();
            done.cursor = rest(&edited, before(&edited, end));
            (done.edit, done.insert) = (Some((range, with)), false);
        }
        let clipboard = last.clipboard;
        self.last = Some(last);
        Ok(self.apply(done, clipboard, text))
    }
}

impl Repeat {
    /// Plain typing at the cursor.
    pub(super) fn typing() -> Repeat {
        Repeat { change: Change::Insert(Place::Before), count: None, clipboard: false, inserted: String::new() }
    }
}
