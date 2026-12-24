//! The properties of a note as a small ordered map, and how a change to them reaches its text.

use logic::{
    front::{self, PropertyValue},
    lang::tr,
};

use crate::traits::LibraryError;

/// The properties of a note, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties(Vec<(String, PropertyValue)>);

impl From<Vec<(String, PropertyValue)>> for Properties {
    fn from(all: Vec<(String, PropertyValue)>) -> Self {
        Properties(all)
    }
}

impl Properties {
    /// The properties in a note's text. `Invalid` when its block cannot be edited safely: what is read of
    /// it could not be trusted either.
    pub fn of(text: &str) -> Result<Properties, LibraryError> {
        match front::front_matter_problem(text) {
            Some(why) => Err(LibraryError::Invalid(why)),
            None => Ok(front::properties(text).into()),
        }
    }

    /// The value of a property; `Null` when there is no such property.
    pub fn get(&self, name: &str) -> &PropertyValue {
        self.0.iter().find(|(k, _)| k == name).map_or(&PropertyValue::Null, |(_, v)| v)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|(k, _)| k == name)
    }

    /// Gives a property a value, at its place, or at the end when it is new.
    pub fn set(&mut self, name: &str, value: PropertyValue) {
        match self.0.iter_mut().find(|(k, _)| k == name) {
            Some((_, old)) => *old = value,
            None => self.0.push((name.to_string(), value)),
        }
    }

    pub fn remove(&mut self, name: &str) {
        self.0.retain(|(k, _)| k != name);
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &PropertyValue)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v))
    }

    pub fn as_slice(&self) -> &[(String, PropertyValue)] {
        &self.0
    }

    /// Gives these values to the properties that are empty. One of `replace` also gives way when it still
    /// holds the very value it has there.
    pub(crate) fn fill(&mut self, values: &Properties, replace: &Properties) {
        for (name, value) in values.iter() {
            let now = self.get(name);
            if is_empty(now) || replace.contains(name) && now == replace.get(name) {
                self.set(name, value.clone());
            }
        }
    }

    /// The text of a note once it has these properties in place of `old`, the ones it holds. Only the lines
    /// of those that differ change.
    pub(crate) fn write(&self, old: &Properties, text: &str) -> Result<String, LibraryError> {
        let mut out = text.to_string();
        for (name, _) in old.iter().filter(|(name, _)| !self.contains(name)) {
            out = front::remove_property(&out, name);
        }
        // A new property without a value is none.
        let differs = |(name, value): &(&str, &PropertyValue)| old.get(name) != *value;
        for (name, value) in self.iter().filter(differs) {
            out = front::set_property(&out, name, value);
        }
        // The editor gives a text back unchanged when it cannot write exactly what it was asked.
        let now = Properties::from(front::properties(&out));
        let gone = old.iter().all(|(name, _)| self.contains(name) || !now.contains(name));
        if gone && self.iter().filter(differs).all(|(name, value)| same_written(now.get(name), value)) {
            return Ok(out);
        }
        let why =
            tr("The properties cannot be written safely", "Les propriétés ne peuvent pas être écrites sans risque");
        Err(LibraryError::Invalid(why.to_string()))
    }
}

/// What was asked is what is read back. Empty items of a list are never written.
fn same_written(read: &PropertyValue, asked: &PropertyValue) -> bool {
    match (read, asked) {
        (PropertyValue::List(read), PropertyValue::List(asked)) => {
            read.iter().eq(asked.iter().filter(|i| !i.is_empty()))
        }
        _ => read == asked,
    }
}

/// Nothing in it: no value, an empty text, a list without items. A text of spaces is a value.
pub(crate) fn is_empty(v: &PropertyValue) -> bool {
    match v {
        PropertyValue::Null => true,
        PropertyValue::Text(s) => s.is_empty(),
        PropertyValue::List(items) => items.iter().all(String::is_empty),
        PropertyValue::Number(_) | PropertyValue::Bool(_) => false,
    }
}
