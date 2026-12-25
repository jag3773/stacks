//! The properties of two notes in one.

use std::collections::HashSet;

use logic::front::PropertyValue;

use crate::{
    js::{re, trim},
    library::{Properties, is_empty},
    text::as_text,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    /// The kept note had no value.
    Fill,
    /// Its list gains items.
    Union,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyChange {
    pub property: String,
    pub kind: ChangeKind,
    /// The whole value to write.
    pub value: PropertyValue,
    /// What is new in it, for the preview.
    pub added: PropertyValue,
}

/// A property both notes have, with another value in each.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyConflict {
    pub property: String,
    pub kept: PropertyValue,
    pub other: PropertyValue,
}

pub struct MergeOptions<'a> {
    /// The lists whose items are put together: collections, tags, attachments, aliases.
    pub list_properties: &'a [&'a str],
    /// What is never taken from the other note: its citekey.
    pub skip: &'a [&'a str],
}

/// An item of a list as items are compared: a link without its brackets and alias, a tag without `#`.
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

/// The properties where the notes disagree, for the user to choose: the kept note's value stays unless told
/// otherwise. Lists that are put together never disagree.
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

/// What the kept note gains from the other: the items its lists lack, and a value for each property it has
/// empty. No value it has is replaced.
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
