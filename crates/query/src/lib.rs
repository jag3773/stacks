mod columns;
mod rows;
mod view;

pub use columns::{Column, Source};
pub use rows::{Group, Line, Row, RowSet};
pub use view::View;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    Filter(String),
    Value { id: String, formula: Option<String> },
    Kind(String),
}
