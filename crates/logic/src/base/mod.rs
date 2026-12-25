//! Obsidian's `.base` files: a list of notes with its filters, columns and views, in YAML.
//!
//! `parse` reads the file, `expr` reads one filter expression and `eval` runs it on a note. `names`
//! says what a base tells about the library it shows, `starter` writes the library's and `new` any other.
//! `formula` reads the few formulas a table can show. Ported from
//! the plugin's `src/bases.ts`, whose evaluator is Obsidian itself: the one here is ours.

mod eval;
mod expr;
mod formula;
mod lex;
mod names;
mod new;
mod parse;
mod starter;

pub use eval::{RowFacts, SortKey, evaluate, sort_order};
pub use expr::{Cmp, Expr, Literal, Moment, Operand, compile, parse_expr, unsupported};
pub use formula::{Formula, MainFile, parse_formula};
pub use names::{base_display_names, base_folder, base_property_names, note_property};
pub use new::new_base;
pub use parse::{BaseError, Must, parse_base};
pub use starter::{DEFAULT_BASE_NAME, StarterBase, StarterField, free_base_path, starter_base};

/// A `.base` file. Lists keep the order of the file. What Stacks does not use, such as column sizes
/// and summaries, is left out: the file itself is never written from this.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseConfig {
    /// What every view shows. A view's own filters add to it.
    pub filters: Option<BaseFilter>,
    /// By property id, as written: `status`, `note.status`, `file.name`, `formula.age`.
    pub properties: Vec<(String, BaseProperty)>,
    /// By name, without the `formula.` of its id.
    pub formulas: Vec<(String, String)>,
    pub views: Vec<BaseView>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BaseFilter {
    Expr(String),
    And(Vec<BaseFilter>),
    Or(Vec<BaseFilter>),
    /// None of them is true.
    Not(Vec<BaseFilter>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseProperty {
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseView {
    /// `table`, `cards`, or the type a plugin adds. Empty when the file does not say.
    pub kind: String,
    pub name: String,
    pub filters: Option<BaseFilter>,
    /// The columns, by property id.
    pub order: Vec<String>,
    pub sort: Vec<BaseSort>,
    pub group_by: Option<BaseSort>,
    /// How many rows it shows at most.
    pub limit: Option<usize>,
}

/// A property to sort or group by.
#[derive(Clone, Debug, PartialEq)]
pub struct BaseSort {
    pub property: String,
    pub descending: bool,
}
