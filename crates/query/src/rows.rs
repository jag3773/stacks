use std::ops::Range;

use logic::{front::PropertyValue, markdown::row_kept, path::VaultPath};

use crate::{Column, Unsupported};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: VaultPath,
    pub cells: Vec<PropertyValue>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub value: PropertyValue,
    pub rows: Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowSet {
    pub columns: Vec<Column>,
    pub rows: Vec<Row>,
    pub groups: Vec<Group>,
    pub total: usize,
    pub unsupported: Vec<Unsupported>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Group(usize, usize),
    Row(usize),
}

impl RowSet {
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
