use std::collections::HashSet;

use serde_json::Value;

use crate::{
    identifiers::canonical_isbn,
    js::{re, trim},
    metadata::types::{ReferenceData, SplitNames},
    names::{PersonName, display_name, family_of},
    text::json_text,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub label: String,
    pub citekey: Option<String>,
    pub zotero_key: Option<String>,
    pub zotero_library: Option<String>,
    pub source_type: String,
    pub data: ReferenceData,
    pub tags: Vec<Tag>,
    pub collections: Vec<String>,
    pub attachments: Vec<String>,
    pub added: Option<String>,
    pub notes: Vec<String>,
    pub unmapped: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tag {
    pub tag: String,
    pub automatic: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub record: String,
    pub problem: String,
}

impl Diagnostic {
    pub fn new(record: impl Into<String>, problem: impl Into<String>) -> Diagnostic {
        Diagnostic { record: record.into(), problem: problem.into() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub records: Vec<Record>,
    pub diagnostics: Vec<Diagnostic>,
    pub collections: Vec<String>,
}

pub(crate) fn fill(message: &str, values: &[&str]) -> String {
    let mut values = values.iter();
    let mut out = String::new();
    for (i, part) in message.split("{}").enumerate() {
        if i > 0 {
            out.push_str(values.next().unwrap_or(&""));
        }
        out.push_str(part);
    }
    out
}

pub(crate) fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

pub fn split_keywords(s: &str) -> Vec<String> {
    let separator = if s.contains(';') { ';' } else { ',' };
    unique(s.split(separator).filter_map(filled))
}

pub(crate) fn tags(keywords: Vec<String>) -> Vec<Tag> {
    keywords.into_iter().map(|tag| Tag { tag, automatic: false }).collect()
}

pub(crate) fn filled(s: &str) -> Option<String> {
    Some(trim(s)).filter(|s| !s.is_empty()).map(String::from)
}

pub(crate) fn json_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => filled(s),
        n @ Value::Number(_) => Some(json_text(n)),
        _ => None,
    }
}

pub(crate) fn first_isbn(field: &str) -> Option<String> {
    re!(r"[\s,;]+").split(field).find_map(canonical_isbn)
}

#[derive(Default)]
pub(crate) struct People {
    pub authors: Vec<PersonName>,
    pub editors: Vec<PersonName>,
    pub translators: Vec<PersonName>,
    pub contributors: Vec<PersonName>,
}

impl People {
    pub fn into_data(self) -> ReferenceData {
        let shown = |names: &[PersonName]| names.iter().map(display_name).collect::<Vec<_>>();
        let split = |names: Vec<PersonName>| names.into_iter().map(Some).collect::<Vec<_>>();
        let first = if self.authors.is_empty() { &self.editors } else { &self.authors };
        ReferenceData {
            family_names: first.iter().map(family_of).collect(),
            authors: shown(&self.authors),
            editors: shown(&self.editors),
            translators: shown(&self.translators),
            contributors: shown(&self.contributors),
            names: SplitNames {
                authors: split(self.authors),
                editors: split(self.editors),
                translators: split(self.translators),
                contributors: split(self.contributors),
            },
            ..ReferenceData::default()
        }
    }
}
