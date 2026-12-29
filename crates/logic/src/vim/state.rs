//! What Vim mode remembers between two keys, and what the editor may ask it.

use std::collections::VecDeque;

use super::mapping::{Held, Mapping};
use super::motions::Find;
use super::operators::{Change, Operator};
use super::put::Register;
use super::read::{TextRead, line, settle};
use super::search::Search;
use super::{Key, KeyCode, Mode, Vimrc};

/// Vim mode for one editor. Keep it as long as the editor: the registers and `.` pass from one note to the next.
#[derive(Debug, Default)]
pub struct VimState {
    pub(super) mode: Mode,
    pub(super) pending: Pending,
    pub(super) prompt: Option<Prompt>,
    /// The two ends of the selection, in visual mode.
    pub(super) anchor: usize,
    pub(super) head: usize,
    /// The column `j` and `k` aim at, good while the cursor is where they left it.
    pub(super) goal: Option<(usize, usize)>,
    /// The same for `gj` and `gk`; what they aim at is the reader's to say.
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
    /// A key that means nothing here was typed. Only the reading of `.obsidian.vimrc` looks at it.
    pub(super) unknown: bool,
}

/// The command being typed.
#[derive(Clone, Debug, Default)]
pub(super) struct Pending {
    pub count: Option<usize>,
    /// The operator, and the count typed before it.
    pub operator: Option<(Operator, Option<usize>)>,
    pub clipboard: bool,
    pub prefix: Option<Prefix>,
    /// The keys so far, to show.
    pub shown: String,
}

/// A key that needs the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Prefix {
    Go,
    Find { forward: bool, till: bool },
    Fill,
    Object { around: bool },
    Register,
}

/// The line typed after `:`, `/` or `?`.
#[derive(Clone, Debug)]
pub(super) struct Prompt {
    pub lead: char,
    pub text: String,
}

/// An insertion under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Insertion {
    /// Where the typing began and the length of the text then; None after the cursor was moved away.
    pub from: Option<(usize, usize)>,
}

/// The last change, for `.`.
#[derive(Clone, Debug)]
pub(super) struct Repeat {
    pub change: Change,
    pub count: Option<usize>,
    pub clipboard: bool,
    pub inserted: String,
}

impl Pending {
    /// The counts before and after the operator multiply.
    pub fn total(&self) -> Option<usize> {
        match (self.operator.and_then(|o| o.1), self.count) {
            (Some(a), Some(b)) => Some(a.saturating_mul(b).min(MOST)),
            (a, b) => a.or(b),
        }
    }
}

/// The largest count: more lines than a note has.
pub(super) const MOST: usize = 1_000_000;

impl VimState {
    pub fn new() -> VimState {
        VimState::default()
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Takes the mappings and options of `.obsidian.vimrc`.
    pub fn configure(&mut self, rc: &Vimrc) {
        self.mappings = rc.mappings.clone();
        self.clipboard_unnamed = rc.clipboard_unnamed;
        self.held.clear();
    }

    /// The end of the selection that moves, in visual mode: the character the block cursor covers.
    pub fn head(&self) -> Option<usize> {
        self.is_visual().then_some(self.head)
    }

    /// The command typed so far (`2d`), to show.
    pub fn pending(&self) -> &str {
        &self.pending.shown
    }

    /// The line being typed after `:`, `/` or `?`, that character first.
    pub fn prompt(&self) -> Option<String> {
        self.prompt.as_ref().map(|p| format!("{}{}", p.lead, p.text))
    }

    /// A key is held: it may start a longer mapping. See `timeout`.
    pub fn waiting(&self) -> bool {
        !self.held.is_empty()
    }

    /// Back to normal mode with nothing pending: another note is shown, or the text changed by other means. The
    /// registers, the last search and the last change stay. The editor drops its selection itself.
    pub fn reset(&mut self) {
        self.mode = Mode::Normal;
        self.pending = Pending::default();
        (self.prompt, self.goal, self.insertion) = (None, None, None);
        self.held.clear();
    }

    /// This key may put the system clipboard's text: `set_clipboard` must come before it is fed.
    pub fn wants_clipboard(&self, key: &Key) -> bool {
        if self.mode == Mode::Insert || self.prompt.is_some() {
            return false;
        }
        // Any key may end a mapping that puts.
        let puts = |k: &Key| matches!(k.code, KeyCode::Char('p' | 'P' | '.'));
        let mapped =
            |m: &Mapping| m.rhs.iter().any(puts) && (self.clipboard_unnamed || m.rhs.contains(&Key::char('"')));
        let repeats = *key == Key::char('.') && self.last.as_ref().is_some_and(|l| l.clipboard);
        puts(key) && (self.clipboard_unnamed || self.pending.clipboard) || repeats || self.mappings.iter().any(mapped)
    }

    /// The system clipboard's text, for the next key.
    pub fn set_clipboard(&mut self, text: &str) {
        // A text we put there keeps its kind; from elsewhere, a final line break means whole lines.
        if self.clipboard.text != text {
            self.clipboard = Register { text: text.to_string(), lines: text.ends_with('\n') };
        }
    }

    pub(super) fn is_visual(&self) -> bool {
        matches!(self.mode, Mode::Visual | Mode::VisualLine)
    }

    /// The register a put reads.
    pub(super) fn read_register(&self, clipboard: bool) -> &Register {
        if clipboard || self.clipboard_unnamed { &self.clipboard } else { &self.register }
    }

    /// Keeps what a deletion or a yank took; true when the system clipboard gets it too.
    pub(super) fn keep(&mut self, taken: &Register, clipboard: bool) -> bool {
        self.register = taken.clone();
        let system = (clipboard || self.clipboard_unnamed) && !taken.text.is_empty();
        if system {
            self.clipboard = taken.clone();
        }
        system
    }

    /// Where the cursor of the state is: its own in visual mode, else the editor's.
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
