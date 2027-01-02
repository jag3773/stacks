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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseConfig {
    pub filters: Option<BaseFilter>,
    pub properties: Vec<(String, BaseProperty)>,
    pub formulas: Vec<(String, String)>,
    pub views: Vec<BaseView>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BaseFilter {
    Expr(String),
    And(Vec<BaseFilter>),
    Or(Vec<BaseFilter>),
    Not(Vec<BaseFilter>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseProperty {
    pub display_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BaseView {
    pub kind: String,
    pub name: String,
    pub filters: Option<BaseFilter>,
    pub order: Vec<String>,
    pub sort: Vec<BaseSort>,
    pub group_by: Option<BaseSort>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BaseSort {
    pub property: String,
    pub descending: bool,
}
