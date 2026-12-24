//! What every importer gives. A Zotero item, a CSL-JSON item, a BibTeX entry and a RIS record all become a
//! `Record`, which `plan` matches to notes the same way whatever the file was.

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
    /// How messages name the record: its citekey, or its place in the file.
    pub label: String,
    /// The key the file gives: the `id` of CSL, the key of a BibTeX entry, the `ID` of RIS.
    pub citekey: Option<String>,
    /// The key of a Zotero item, which the zotero://select links of notes hold.
    pub zotero_key: Option<String>,
    /// The Zotero library of that key, as those links write it ("groups/123"). `None`: the personal one.
    pub zotero_library: Option<String>,
    /// The type as the file writes it: "journalArticle", "article-journal", "@inproceedings", "JOUR".
    pub source_type: String,
    pub data: ReferenceData,
    /// The tags as written.
    pub tags: Vec<Tag>,
    /// The names of the collections it is in.
    pub collections: Vec<String>,
    /// The files attached, as the file names them. They are looked up in the vault and never copied.
    pub attachments: Vec<String>,
    /// The day it was added to its library, in ISO form.
    pub added: Option<String>,
    /// Its notes, in HTML or plain text. Written only in a note the import creates.
    pub notes: Vec<String>,
    /// The fields with a value that the import does not keep.
    pub unmapped: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tag {
    pub tag: String,
    /// It came from a catalogue or a feed, not from the user.
    pub automatic: bool,
}

/// Something wrong with a record, or with the file around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// The key of the record, or its place: "line 12".
    pub record: String,
    pub problem: String,
}

impl Diagnostic {
    pub fn new(record: impl Into<String>, problem: impl Into<String>) -> Diagnostic {
        Diagnostic { record: record.into(), problem: problem.into() }
    }
}

/// What a file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub records: Vec<Record>,
    pub diagnostics: Vec<Diagnostic>,
    /// Every collection the file names, even an empty one, so that each can be given a rule.
    pub collections: Vec<String>,
}

/// A message with its values in the place of each `{}`, in order.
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

/// The texts once each, in their first order.
pub(crate) fn unique(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

/// The tags of a list typed as one text: "a, b; c". With a semicolon, commas belong to the tags.
pub fn split_keywords(s: &str) -> Vec<String> {
    let separator = if s.contains(';') { ';' } else { ',' };
    unique(s.split(separator).filter_map(filled))
}

pub(crate) fn tags(keywords: Vec<String>) -> Vec<Tag> {
    keywords.into_iter().map(|tag| Tag { tag, automatic: false }).collect()
}

/// The text without the spaces around it; `None` when nothing is left.
pub(crate) fn filled(s: &str) -> Option<String> {
    Some(trim(s)).filter(|s| !s.is_empty()).map(String::from)
}

/// A value of a JSON file as text, when it is a text that holds something or a number.
pub(crate) fn json_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => filled(s),
        n @ Value::Number(_) => Some(json_text(n)),
        _ => None,
    }
}

/// The first valid ISBN of a field, as an ISBN-13.
pub(crate) fn first_isbn(field: &str) -> Option<String> {
    re!(r"[\s,;]+").split(field).find_map(canonical_isbn)
}

/// The people of a record, by role, each name split as the file splits it.
#[derive(Default)]
pub(crate) struct People {
    pub authors: Vec<PersonName>,
    pub editors: Vec<PersonName>,
    pub translators: Vec<PersonName>,
    pub contributors: Vec<PersonName>,
}

impl People {
    /// Metadata with these people and nothing else yet.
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
