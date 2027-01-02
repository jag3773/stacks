use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::VaultPath,
};

use crate::traits::LibraryError;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Properties(Vec<(String, PropertyValue)>);

impl From<Vec<(String, PropertyValue)>> for Properties {
    fn from(all: Vec<(String, PropertyValue)>) -> Self {
        Properties(all)
    }
}

impl Properties {
    pub fn of(text: &str) -> Result<Properties, LibraryError> {
        match front::front_matter_problem(text) {
            Some(why) => Err(LibraryError::Invalid(why)),
            None => Ok(front::properties(text).into()),
        }
    }

    pub fn get(&self, name: &str) -> &PropertyValue {
        self.0.iter().find(|(k, _)| k == name).map_or(&PropertyValue::Null, |(_, v)| v)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|(k, _)| k == name)
    }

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

    pub(crate) fn fill(&mut self, values: &Properties, replace: &Properties) {
        for (name, value) in values.iter() {
            let now = self.get(name);
            if is_empty(now) || replace.contains(name) && now == replace.get(name) {
                self.set(name, value.clone());
            }
        }
    }

    pub(crate) fn write(&self, old: &Properties, text: &str) -> Result<String, LibraryError> {
        let mut out = text.to_string();
        for (name, _) in old.iter().filter(|(name, _)| !self.contains(name)) {
            out = front::remove_property(&out, name);
        }
        let differs = |(name, value): &(&str, &PropertyValue)| old.get(name) != *value;
        let (there, new): (Vec<_>, Vec<_>) = self.iter().filter(differs).partition(|(name, _)| old.contains(name));
        for (name, value) in there {
            out = front::set_property(&out, name, value);
        }
        out = with_new(&out, &new)
            .unwrap_or_else(|| new.iter().fold(out, |out, (name, value)| front::set_property(&out, name, value)));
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

fn with_new(text: &str, new: &[(&str, &PropertyValue)]) -> Option<String> {
    let at = front::block(text).filter(|_| new.len() > 1)?;
    let mut lines = String::new();
    for (name, value) in new {
        let alone = front::set_property("", name, value);
        lines.push_str(&alone[front::block(&alone)?]);
    }
    if text.lines().next().is_some_and(|first| text[first.len()..].starts_with("\r\n")) {
        lines = lines.replace('\n', "\r\n");
    }
    let out = format!("{}{lines}{}", &text[..at.end], &text[at.end..]);
    let (now, mut wanted) = (front::properties(&out), front::properties(text));
    wanted.extend(new.iter().map(|(name, value)| (name.to_string(), (*value).clone())));
    let same = |a: &(String, PropertyValue), b: &(String, PropertyValue)| a.0 == b.0 && same_written(&a.1, &b.1);
    let holds = front::front_matter_problem(&out).is_none()
        && front::block(&out) == Some(at.start..at.end + lines.len())
        && now.len() == wanted.len()
        && now.iter().zip(&wanted).all(|(a, b)| same(a, b));
    holds.then_some(out)
}

fn same_written(read: &PropertyValue, asked: &PropertyValue) -> bool {
    match (read, asked) {
        (PropertyValue::List(read), PropertyValue::List(asked)) => {
            read.iter().eq(asked.iter().filter(|i| !i.is_empty()))
        }
        _ => read == asked,
    }
}

pub(crate) fn cannot_carry(name: &str, from: &VaultPath) -> LibraryError {
    let why = tr(
        "The property {} of {drop} cannot be carried over: copy it by hand first",
        "La propriété {} de {drop} ne peut pas être reprise : copiez-la d'abord à la main",
    );
    LibraryError::Invalid(why.replace("{drop}", from.stem()).replace("{}", name))
}

pub(crate) fn is_empty(v: &PropertyValue) -> bool {
    match v {
        PropertyValue::Null => true,
        PropertyValue::Text(s) => s.is_empty(),
        PropertyValue::List(items) => items.iter().all(String::is_empty),
        PropertyValue::Number(_) | PropertyValue::Bool(_) => false,
    }
}
