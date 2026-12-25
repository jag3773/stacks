//! List views: the notes a `.base` file asks for, as rows. `View::new` reads one view of a base once, `View::rows`
//! asks the index. Nothing is written, neither in the vault nor in the index.
//!
//! What a view asks that this program does not know filters nothing and shows nothing, and is named in
//! `RowSet::unsupported`.

mod columns;
mod rows;
mod view;

pub use columns::{Column, Source};
pub use rows::{Group, Line, Row, RowSet};
pub use view::View;

/// Something a view asks that this program cannot do, as the file writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// It filters nothing.
    Filter(String),
    /// A column, or a value to sort or group by, that stays empty: its id, and its formula if it is one.
    Value { id: String, formula: Option<String> },
    /// `cards`, `list`, `map`…: shown as a table.
    Kind(String),
}
