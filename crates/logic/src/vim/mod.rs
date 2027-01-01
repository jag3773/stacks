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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOp {
    MoveCursor(usize),
    Select(Range<usize>),
    Replace { range: Range<usize>, with: String },
    SetMode(Mode),
    Undo,
    Redo,
    Yank { text: String, linewise: bool },
    Search { pattern: String, forward: bool },
    Command(String),
    Pass(Key),
}

pub fn feed(state: &mut VimState, key: &Key, text: &dyn TextRead) -> Vec<EditOp> {
    mapping::run(state, Some(key), text)
}

pub fn timeout(state: &mut VimState, text: &dyn TextRead) -> Vec<EditOp> {
    mapping::run(state, None, text)
}
