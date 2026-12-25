//! Properties: the YAML block at the top of a note, read as typed values and edited one key at a time.
//!
//! Reading goes through a YAML parser. Writing never does: `edit` replaces the lines of one key and
//! leaves every other byte alone, comments and order included.

mod cells;
mod edit;
mod list;
mod locate;
mod raw;
mod read;
mod write;

pub use cells::{Property, cells, is_date, join_items, retyped, split_items};
pub use edit::{front_matter_problem, remove_property, rename_property, set_property};
pub use raw::{add_lines, nested_lines};
pub use read::{block, get_property, properties, read_problem, typed};

/// The value of a property.
#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Text(String),
    Number(f64),
    Bool(bool),
    List(Vec<String>),
    Null,
}

impl PropertyValue {
    /// The value as one text: a list is joined with commas, nothing is empty, a whole number has no
    /// decimal point.
    pub fn text(&self) -> String {
        match self {
            PropertyValue::Text(s) => s.clone(),
            PropertyValue::Number(n) => n.to_string(),
            PropertyValue::Bool(b) => b.to_string(),
            PropertyValue::List(items) => items.join(", "),
            PropertyValue::Null => String::new(),
        }
    }

    /// The value as a list: one value is a list of one, nothing is an empty list.
    pub fn items(&self) -> Vec<String> {
        match self {
            PropertyValue::List(items) => items.clone(),
            other => Some(other.text()).filter(|s| !s.is_empty()).into_iter().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items().iter().all(|item| item.trim().is_empty())
    }
}

impl From<&str> for PropertyValue {
    fn from(s: &str) -> Self {
        PropertyValue::Text(s.to_string())
    }
}

impl From<String> for PropertyValue {
    fn from(s: String) -> Self {
        PropertyValue::Text(s)
    }
}

impl From<Vec<String>> for PropertyValue {
    fn from(items: Vec<String>) -> Self {
        PropertyValue::List(items)
    }
}
