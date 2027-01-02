use std::collections::VecDeque;

use super::mapping::{Held, Mapping};
use super::motions::Find;
use super::operators::{Change, Operator};
use super::put::Register;
use super::read::{TextRead, line, settle};
use super::search::Search;
use super::{Key, KeyCode, Mode, Vimrc};

#[derive(Debug, Default)]
pub struct VimState {
    pub(super) mode: Mode,
    pub(super) pending: Pending,
    pub(super) prompt: Option<Prompt>,
    pub(super) anchor: usize,
    pub(super) head: usize,
    pub(super) goal: Option<(usize, usize)>,
    pub(super) aim: Option<(usize, usize)>,
    pub(super) find: Option<Find>,
    pub(super) search: Option<Search>,
    pub(super) register: Register,
    clipboard: Register,
    clipboard_unnamed: bool,
    pub(super) insertion: Option<Insertion>,
    pub(super) last: Option<Repeat>,
    pub(super) mappings: Vec<Mapping>,
    pub(super) held: VecDeque<Held>,
    pub(super) unknown: bool,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Pending {
    pub count: Option<usize>,
    pub operator: Option<(Operator, Option<usize>)>,
    pub clipboard: bool,
    pub prefix: Option<Prefix>,
    pub shown: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Prefix {
    Go,
    Find { forward: bool, till: bool },
    Fill,
    Object { around: bool },
    Register,
}

#[derive(Clone, Debug)]
pub(super) struct Prompt {
    pub lead: char,
    pub text: String,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Insertion {
    pub from: Option<(usize, usize)>,
}

#[derive(Clone, Debug)]
pub(super) struct Repeat {
    pub change: Change,
    pub count: Option<usize>,
    pub clipboard: bool,
    pub inserted: String,
}

impl Pending {
    pub fn total(&self) -> Option<usize> {
        match (self.operator.and_then(|o| o.1), self.count) {
            (Some(a), Some(b)) => Some(a.saturating_mul(b).min(MOST)),
            (a, b) => a.or(b),
        }
    }
}

pub(super) const MOST: usize = 1_000_000;

impl VimState {
    pub fn new() -> VimState {
        VimState::default()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn configure(&mut self, rc: &Vimrc) {
        self.mappings = rc.mappings.clone();
        self.clipboard_unnamed = rc.clipboard_unnamed;
        self.held.clear();
    }

    pub fn head(&self) -> Option<usize> {
        self.is_visual().then_some(self.head)
    }

    pub fn pending(&self) -> &str {
        &self.pending.shown
    }

    pub fn prompt(&self) -> Option<String> {
        self.prompt.as_ref().map(|p| format!("{}{}", p.lead, p.text))
    }

    pub fn waiting(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn reset(&mut self) {
        self.mode = Mode::Normal;
        self.pending = Pending::default();
        (self.prompt, self.goal, self.insertion) = (None, None, None);
        self.held.clear();
    }

    pub fn wants_clipboard(&self, key: &Key) -> bool {
        if self.mode == Mode::Insert || self.prompt.is_some() {
            return false;
        }
        let puts = |k: &Key| matches!(k.code, KeyCode::Char('p' | 'P' | '.'));
        let mapped =
            |m: &Mapping| m.rhs.iter().any(puts) && (self.clipboard_unnamed || m.rhs.contains(&Key::char('"')));
        let repeats = *key == Key::char('.') && self.last.as_ref().is_some_and(|l| l.clipboard);
        puts(key) && (self.clipboard_unnamed || self.pending.clipboard) || repeats || self.mappings.iter().any(mapped)
    }

    pub fn set_clipboard(&mut self, text: &str) {
        if self.clipboard.text != text {
            self.clipboard = Register { text: text.to_string(), lines: text.ends_with('\n') };
        }
    }

    pub(super) fn is_visual(&self) -> bool {
        matches!(self.mode, Mode::Visual | Mode::VisualLine)
    }

    pub(super) fn read_register(&self, clipboard: bool) -> &Register {
        if clipboard || self.clipboard_unnamed { &self.clipboard } else { &self.register }
    }

    pub(super) fn keep(&mut self, taken: &Register, clipboard: bool) -> bool {
        self.register = taken.clone();
        let system = (clipboard || self.clipboard_unnamed) && !taken.text.is_empty();
        if system {
            self.clipboard = taken.clone();
        }
        system
    }

    pub(super) fn place(&mut self, text: &dyn TextRead) -> usize {
        if self.is_visual() {
            self.anchor = settle(text, self.anchor);
            self.head = settle(text, self.head);
            return self.head;
        }
        let at = settle(text, text.cursor());
        let here = line(text, at);
        if self.mode == Mode::Normal && at == here.end { here.last(text) } else { at }
    }
}
