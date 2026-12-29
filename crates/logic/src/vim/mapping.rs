//! The mappings of `.obsidian.vimrc`: keys that stand for other keys. They unfold inside one `feed`, so that a
//! mapping is one undo step whatever it does.

use std::collections::VecDeque;

use super::command::Stop;
use super::read::StrText;
use super::state::VimState;
use super::{EditOp, Key, KeyCode, Mode, TextRead};

/// The modes a mapping holds in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    pub normal: bool,
    /// Visual mode, by character or by line.
    pub visual: bool,
    /// After an operator, where a motion is awaited.
    pub operator: bool,
    pub insert: bool,
}

/// The keys `lhs` stand for the keys `rhs`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    pub modes: Modes,
    pub lhs: Vec<Key>,
    pub rhs: Vec<Key>,
    /// The keys of `rhs` may be mapped in turn (`nmap`, and not `nnoremap`).
    pub recursive: bool,
}

/// A key on its way in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub(super) key: Key,
    /// It may start or follow a mapping.
    maps: bool,
    /// The user typed it; false when a mapping wrote it.
    typed: bool,
}

/// Mappings unfolded for one key before giving up: `nmap a b` and `nmap b a` would never end. Vim's own limit.
const MOST_UNFOLDED: usize = 1000;

/// The text as the operations found so far leave it, for the next key of the same call.
#[derive(Default)]
struct Draft {
    text: Option<String>,
    cursor: Option<usize>,
}

struct Moved<'a>(&'a dyn TextRead, usize);

impl TextRead for Moved<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
    fn slice(&self, range: std::ops::Range<usize>) -> String {
        self.0.slice(range)
    }
    fn cursor(&self) -> usize {
        self.1
    }
    fn byte(&self, at: usize) -> u8 {
        self.0.byte(at)
    }
    fn line_start(&self, at: usize) -> usize {
        self.0.line_start(at)
    }
    fn line_break(&self, at: usize) -> usize {
        self.0.line_break(at)
    }
    fn lays_out(&self) -> bool {
        self.0.lays_out()
    }
    fn displayed(&self, at: usize, down: bool, aim: Option<usize>) -> Option<(usize, usize)> {
        self.0.displayed(at, down, aim)
    }
}

impl Draft {
    /// Runs one key on the draft; `ops` tells what it did.
    fn step(&self, state: &mut VimState, held: Held, last: bool, text: &dyn TextRead) -> Result<Vec<EditOp>, Stop> {
        let cursor = self.cursor.unwrap_or_else(|| text.cursor());
        let edited = self.text.as_ref().map(|text| StrText { text, cursor });
        let moved = Moved(text, cursor);
        let text: &dyn TextRead = edited.as_ref().map_or(&moved as &dyn TextRead, |t| t);
        let done = match state.mode {
            Mode::Insert => state.insert_key(&held.key, last && held.typed, text),
            _ => state.command_key(&held.key, text),
        };
        if let Err(stop) = done {
            state.pending = Default::default();
            state.unknown |= stop == Stop::Unknown;
        }
        done
    }

    fn follow(&mut self, ops: &[EditOp], base: &dyn TextRead) {
        for op in ops {
            match op {
                EditOp::MoveCursor(at) => self.cursor = Some(*at),
                EditOp::Replace { range, with } => {
                    self.text.get_or_insert_with(|| base.slice(0..base.len())).replace_range(range.clone(), with);
                }
                _ => {}
            }
        }
    }
}

/// Feeds a key, or with None the held ones, to the state.
pub(super) fn run(state: &mut VimState, key: Option<&Key>, text: &dyn TextRead) -> Vec<EditOp> {
    let mut queue = std::mem::take(&mut state.held);
    queue.extend(key.map(|&key| Held { key, maps: true, typed: true }));
    let mut out = Vec::new();
    let mut draft = Draft::default();
    let mut unfolded = 0;
    while let Some(&next) = queue.front() {
        match state.mapping_for(&queue) {
            Match::Longer if key.is_some() => {
                state.held = queue;
                break;
            }
            Match::Whole(rank) => {
                unfolded += 1;
                if unfolded > MOST_UNFOLDED {
                    state.unknown = true;
                    break;
                }
                let Mapping { lhs, rhs, recursive, .. } = &state.mappings[rank];
                queue.drain(..lhs.len());
                // A mapping that starts with itself does not start again there: `nmap j jzz`.
                let itself = rhs.starts_with(lhs);
                let held =
                    |(i, &key): (usize, &Key)| Held { key, maps: *recursive && !(itself && i == 0), typed: false };
                rhs.iter().enumerate().map(held).rev().for_each(|h| queue.push_front(h));
            }
            _ => {
                queue.pop_front();
                match draft.step(state, next, queue.is_empty(), text) {
                    Ok(ops) => {
                        // ponytail: what an undo gives back is unknown here, so a mapping ends at its `u`.
                        if ops.iter().any(|op| matches!(op, EditOp::Undo | EditOp::Redo)) {
                            queue.retain(|h| h.typed);
                        }
                        if !queue.is_empty() {
                            draft.follow(&ops, text);
                        }
                        out.extend(ops);
                    }
                    // A command that fails ends the mapping it is in.
                    Err(_) => queue.retain(|h| h.typed),
                }
            }
        }
    }
    out
}

enum Match {
    None,
    /// The keys may become a longer mapping.
    Longer,
    /// The rank of the mapping the keys start with.
    Whole(usize),
}

impl VimState {
    fn mapping_for(&self, queue: &VecDeque<Held>) -> Match {
        // The character after `f`, `r` or `i`, the line after `:`, and the 0 of 10 are never mapped.
        let zero = self.pending.count.is_some() && queue.front().is_some_and(|h| h.key.code == KeyCode::Char('0'));
        if self.mappings.is_empty() || self.prompt.is_some() || self.pending.prefix.is_some() || zero {
            return Match::None;
        }
        let holds = |m: &Modes| match self.mode {
            Mode::Insert => m.insert,
            Mode::Visual | Mode::VisualLine => m.visual,
            Mode::Normal if self.pending.operator.is_some() => m.operator,
            Mode::Normal => m.normal,
        };
        let mut whole: Option<usize> = None;
        for (rank, m) in self.mappings.iter().enumerate().filter(|(_, m)| holds(&m.modes)) {
            let same = m.lhs.iter().zip(queue).take_while(|(k, h)| **k == h.key && h.maps).count();
            if same == queue.len() && same < m.lhs.len() {
                return Match::Longer;
            }
            if same == m.lhs.len() && whole.is_none_or(|w| self.mappings[w].lhs.len() < same) {
                whole = Some(rank);
            }
        }
        whole.map_or(Match::None, Match::Whole)
    }
}
