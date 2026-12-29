//! The answer of a view: its columns, its rows and their groups.

use std::ops::Range;

use logic::{front::PropertyValue, markdown::row_kept, path::VaultPath};

use crate::{Column, Unsupported};

/// A note, with one value for each column; `Null` when it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: VaultPath,
    pub cells: Vec<PropertyValue>,
}

/// Rows that share a value, side by side.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub value: PropertyValue,
    /// Never empty.
    pub rows: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowSet {
    pub columns: Vec<Column>,
    /// In the order of the view.
    pub rows: Vec<Row>,
    /// None when the view does not group; otherwise every row is in one.
    pub groups: Vec<Group>,
    /// How many notes pass the filters: more than `rows` when the view has a limit.
    pub total: usize,
    pub unsupported: Vec<Unsupported>,
}

/// A line of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The head of a group, and how many of its rows follow.
    Group(usize, usize),
    Row(usize),
}

impl RowSet {
    /// The lines to draw: the rows that hold `text` in a cell, or in one column (`status: read`), under the heads
    /// of their groups.
    pub fn lines(&self, text: &str) -> Vec<Line> {
        let titles: Vec<String> = self.columns.iter().map(|column| column.title.clone()).collect();
        let kept = |row: &usize| {
            let cells: Vec<String> = self.rows[*row].cells.iter().map(PropertyValue::text).collect();
            row_kept(&titles, &cells, text)
        };
        let kept = |rows: Range<usize>| match text.trim().is_empty() {
            true => rows.collect::<Vec<_>>(),
            false => rows.filter(kept).collect(),
        };
        if self.groups.is_empty() {
            return kept(0..self.rows.len()).into_iter().map(Line::Row).collect();
        }
        let mut out = Vec::new();
        for (i, group) in self.groups.iter().enumerate() {
            let rows = kept(group.rows.clone());
            if !rows.is_empty() {
                out.push(Line::Group(i, rows.len()));
                out.extend(rows.into_iter().map(Line::Row));
            }
        }
        out
    }
}
