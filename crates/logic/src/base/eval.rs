use std::cmp::Ordering;

use super::{
    BaseFilter,
    expr::{Cmp, Expr, Literal, Moment, Operand, compile, moment},
};
use crate::{front::PropertyValue, lang::fold, path::VaultPath};

pub trait RowFacts {
    fn property(&self, name: &str) -> Option<PropertyValue>;
    fn path(&self) -> &VaultPath;
    fn tags(&self) -> Vec<String>;
}

pub fn evaluate(filter: &BaseFilter, row: &dyn RowFacts) -> bool {
    compile(filter).keeps(row)
}

impl Expr {
    pub fn keeps(&self, row: &dyn RowFacts) -> bool {
        self.holds(row) != Some(false)
    }

    fn holds(&self, row: &dyn RowFacts) -> Option<bool> {
        Some(match self {
            Expr::Unsupported(_) => return None,
            Expr::Not(inner) => !inner.holds(row)?,
            Expr::And(list) => return decide(list, false, row),
            Expr::Or(list) => return decide(list, true, row),
            Expr::InFolder(folder) => row.path().is_in(folder),
            Expr::HasTag(wanted) => {
                let tags = row.tags();
                wanted.iter().any(|w| tags.iter().any(|t| is_tag(t, w)))
            }
            Expr::HasProperty(name) => row.property(name).is_some(),
            Expr::IsEmpty(name) => match row.property(name) {
                None | Some(PropertyValue::Null) => true,
                Some(PropertyValue::Text(s)) => s.is_empty(),
                Some(PropertyValue::List(items)) => items.is_empty(),
                Some(_) => false,
            },
            Expr::Contains { property, value } => match row.property(property) {
                Some(PropertyValue::List(items)) => items.into_iter().any(|i| equals(&i.into(), value)),
                Some(PropertyValue::Text(text)) => matches!(value, Literal::Text(part) if text.contains(part.as_str())),
                _ => false,
            },
            Expr::Compare { left, cmp, right } => match left {
                Operand::Extension => {
                    let same = matches!(right, Literal::Text(e) if e.to_lowercase() == row.path().extension());
                    same == (*cmp == Cmp::Eq)
                }
                Operand::Property(name) => compare(&row.property(name).unwrap_or(PropertyValue::Null), *cmp, right),
            },
        })
    }
}

fn decide(list: &[Expr], settles: bool, row: &dyn RowFacts) -> Option<bool> {
    let mut known = true;
    for expr in list {
        match expr.holds(row) {
            Some(b) if b == settles => return Some(settles),
            Some(_) => {}
            None => known = false,
        }
    }
    known.then_some(!settles)
}

fn is_tag(tag: &str, wanted: &str) -> bool {
    let key = |s: &str| s.trim_start_matches('#').to_lowercase();
    let (tag, wanted) = (key(tag), key(wanted));
    tag.strip_prefix(&wanted).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn compare(value: &PropertyValue, cmp: Cmp, with: &Literal) -> bool {
    match cmp {
        Cmp::Eq => equals(value, with),
        Cmp::Ne => !equals(value, with),
        Cmp::Lt => order(value, with).is_some_and(Ordering::is_lt),
        Cmp::Le => order(value, with).is_some_and(Ordering::is_le),
        Cmp::Gt => order(value, with).is_some_and(Ordering::is_gt),
        Cmp::Ge => order(value, with).is_some_and(Ordering::is_ge),
    }
}

fn equals(value: &PropertyValue, with: &Literal) -> bool {
    match (value, with) {
        (PropertyValue::Text(a), Literal::Text(b)) => a == b,
        (PropertyValue::Bool(a), Literal::Bool(b)) => a == b,
        (PropertyValue::Number(a), Literal::Text(b)) => number(b) == Some(*a),
        _ => order(value, with) == Some(Ordering::Equal),
    }
}

fn order(value: &PropertyValue, with: &Literal) -> Option<Ordering> {
    match (value, with) {
        (PropertyValue::Number(a), Literal::Number(b)) => a.partial_cmp(b),
        (PropertyValue::Text(a), Literal::Number(b)) => number(a)?.partial_cmp(b),
        (PropertyValue::Text(a), Literal::Date(b)) => moment(a).map(|a: Moment| a.cmp(b)),
        _ => None,
    }
}

fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

pub fn sort_order(a: Option<&PropertyValue>, b: Option<&PropertyValue>, descending: bool) -> Ordering {
    SortKey::of(a).order(&SortKey::of(b), descending)
}

#[derive(Clone, Debug)]
pub enum SortKey {
    Bool(bool),
    Number(f64),
    Text(String),
    Empty,
}

impl SortKey {
    pub fn of(value: Option<&PropertyValue>) -> SortKey {
        match value {
            Some(PropertyValue::Bool(b)) => SortKey::Bool(*b),
            Some(PropertyValue::Number(n)) => SortKey::Number(*n),
            Some(value) if !value.is_empty() => SortKey::Text(fold(value.text().trim_start_matches("[["))),
            _ => SortKey::Empty,
        }
    }

    pub fn order(&self, other: &SortKey, descending: bool) -> Ordering {
        let rank = |key: &SortKey| match key {
            SortKey::Bool(_) => 0,
            SortKey::Number(_) => 1,
            SortKey::Text(_) => 2,
            SortKey::Empty => 3,
        };
        let ascending = match (self, other) {
            (SortKey::Empty, _) | (_, SortKey::Empty) => return rank(self).cmp(&rank(other)),
            (SortKey::Bool(a), SortKey::Bool(b)) => a.cmp(b),
            (SortKey::Number(a), SortKey::Number(b)) => a.total_cmp(b),
            (SortKey::Text(a), SortKey::Text(b)) => a.cmp(b),
            _ => rank(self).cmp(&rank(other)),
        };
        if descending { ascending.reverse() } else { ascending }
    }
}
