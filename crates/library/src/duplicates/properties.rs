use std::collections::HashSet;

use logic::front::PropertyValue;

use crate::{
    js::{re, trim},
    library::{Properties, is_empty},
    text::as_text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Fill,
    Union,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyChange {
    pub property: String,
    pub kind: ChangeKind,
    pub value: PropertyValue,
    pub added: PropertyValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyConflict {
    pub property: String,
    pub kept: PropertyValue,
    pub other: PropertyValue,
}

pub struct MergeOptions<'a> {
    pub list_properties: &'a [&'a str],
    pub skip: &'a [&'a str],
}

fn item_key(item: &str) -> String {
    let item = trim(item);
    let item =
        re!(r"^\[\[([^\]|]*)(?:\|[^\]]*)?\]\]$").captures(item).map_or(item, |c| c.get(1).map_or("", |m| m.as_str()));
    item.strip_prefix('#').unwrap_or(item).to_lowercase()
}

fn items(v: &PropertyValue) -> Vec<String> {
    match v {
        PropertyValue::List(items) => items.clone(),
        v if is_empty(v) => Vec::new(),
        one => vec![as_text(one)],
    }
}

pub fn conflicts(keep: &Properties, drop: &Properties, o: &MergeOptions) -> Vec<PropertyConflict> {
    let apart = |name: &str| !o.skip.contains(&name) && !o.list_properties.contains(&name);
    let differ = |name: &str, other: &PropertyValue| {
        let kept = keep.get(name);
        !is_empty(kept) && !is_empty(other) && items(kept) != items(other)
    };
    let both = drop.iter().filter(|(name, other)| apart(name) && differ(name, other));
    both.map(|(name, other)| PropertyConflict {
        property: name.to_string(),
        kept: keep.get(name).clone(),
        other: other.clone(),
    })
    .collect()
}

pub fn merge_properties(keep: &Properties, drop: &Properties, o: &MergeOptions) -> Vec<PropertyChange> {
    let mut changes = Vec::new();
    for (name, theirs) in drop.iter().filter(|(name, v)| !o.skip.contains(name) && !is_empty(v)) {
        let property = name.to_string();
        if o.list_properties.contains(&name) {
            let mut all = items(keep.get(name));
            let mut have: HashSet<String> = all.iter().map(|i| item_key(i)).collect();
            let mut added = items(theirs);
            added.retain(|i| !item_key(i).is_empty() && have.insert(item_key(i)));
            if !added.is_empty() {
                all.extend(added.iter().cloned());
                changes.push(PropertyChange {
                    property,
                    kind: ChangeKind::Union,
                    value: all.into(),
                    added: added.into(),
                });
            }
        } else if is_empty(keep.get(name)) {
            let (value, added) = (theirs.clone(), theirs.clone());
            changes.push(PropertyChange { property, kind: ChangeKind::Fill, value, added });
        }
    }
    changes
}
