//! Vim mode: a state machine that turns keys into edit operations. It edits nothing and draws nothing.
//!
//! The editor owns the text and calls [`feed`] for each key while Vim mode is on. The contract:
//!
//! - Operations run in order. An offset counts in the text as the operations before it left it. After a
//!   `Replace`, a `MoveCursor` or a `Select` always says where the cursor goes.
//! - All the operations of one call are one undo step.
//! - In insert mode the editor types. `feed` answers `Pass(key)`: handle this key as if Vim mode were off. On
//!   Escape the state reads what was typed from the text itself, between the place insertion began and
//!   `TextRead::cursor`; the editor has nothing to report.
//! - Logic reads no clipboard. When [`VimState::wants_clipboard`] says yes for a key, the editor calls
//!   [`VimState::set_clipboard`] before `feed`.
//! - In visual mode `Select` gives the range to paint and [`VimState::head`] the end that moves.
//! - `gj` and `gk` ask the reader where the displayed lines are ([`TextRead::displayed`]).
//! - What the user does without Vim is told: a selection made with the pointer ([`VimState::select`]), a cursor
//!   moved or a text changed during an insertion ([`VimState::cursor_moved`], [`VimState::follow`]).
//! - A key that may start a longer mapping is held. While [`VimState::waiting`] is true the editor may call
//!   [`timeout`] after a second, as Vim does.

mod command;
mod follow;
mod insert;
mod key;
mod mapping;
mod motions;
mod objects;
mod operators;
mod put;
mod read;
mod rewrite;
mod search;
mod state;
mod vimrc;
mod visual;
mod words;

use std::ops::Range;

pub use key::{Key, KeyCode};
pub use mapping::{Mapping, Modes};
pub use read::{StrText, TextRead, rest};
pub use search::matcher;
pub use state::VimState;
pub use vimrc::{Vimrc, parse_vimrc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

/// What the editor must do. See the contract at the top of this module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOp {
    /// Puts the cursor there and drops the selection.
    MoveCursor(usize),
    Select(Range<usize>),
    Replace {
        range: Range<usize>,
        with: String,
    },
    /// The mode is now this one. From `Insert` until the next `SetMode`, Vim counts the typing and the change
    /// that opened it as one undo step.
    SetMode(Mode),
    Undo,
    Redo,
    /// Puts this text on the system clipboard. The unnamed register is kept in the state and asks for nothing.
    Yank {
        text: String,
        linewise: bool,
    },
    /// Highlights the matches of this pattern (see [`matcher`]). The jump is a `MoveCursor` of its own.
    Search {
        pattern: String,
        forward: bool,
    },
    /// A command typed after `:`, without the colon. `w`, `q`, `wq` and `noh` are the known ones; the editor
    /// tells the user about any other.
    Command(String),
    /// The key is not Vim's: the editor handles it as if Vim mode were off.
    Pass(Key),
}

/// Takes one key and says what it does to the text.
pub fn feed(state: &mut VimState, key: &Key, text: &dyn TextRead) -> Vec<EditOp> {
    mapping::run(state, Some(key), text)
}

/// No key followed the held ones in time: they now mean what they mean alone.
pub fn timeout(state: &mut VimState, text: &dyn TextRead) -> Vec<EditOp> {
    mapping::run(state, None, text)
}
