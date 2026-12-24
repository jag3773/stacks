//! What one layer of a web page says about a work, and how layers combine.

use super::types::SplitNames;
use crate::js::{re, trim};

/// What a layer found. People are display names, first name first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// "book", "article"…
    pub kind: Option<String>,
    pub title: Option<String>,
    pub authors: Vec<String>,
    pub editors: Vec<String>,
    pub translators: Vec<String>,
    /// Other people credited, such as narrators. Never used as authors.
    pub contributors: Vec<String>,
    pub language: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub edition: Option<String>,
    pub place: Option<String>,
    pub issn: Option<String>,
    /// In ISO form: YYYY-MM-DD, YYYY-MM or YYYY.
    pub date: Option<String>,
    pub publisher: Option<String>,
    pub journal: Option<String>,
    pub isbn: Option<String>,
    pub doi: Option<String>,
    pub pmid: Option<String>,
    pub url: Option<String>,
    pub abstract_text: Option<String>,
    /// How the names split, when the layer knows (schema.org has given and family names).
    pub names: SplitNames,
}

/// The text ends as a shortened one does.
pub fn truncated(s: &str) -> bool {
    re!(r"(…|\.\.\.)\s*$").is_match(s)
}

/// A text without the mark of its cut.
fn untruncated(s: &str) -> String {
    trim(&re!(r"(…|\.\.\.)\s*$").replace(s, "")).to_string()
}

/// How long JavaScript says a text is.
pub fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Fills each empty text of `$to` from `$from`.
macro_rules! fill_texts {
    ($to:expr, $from:expr, $($field:ident)*) => {
        $(if $to.$field.is_none() { $to.$field.clone_from(&$from.$field); })*
    };
}
pub(crate) use fill_texts;

/// Fills each empty list of people of `$to` from `$from`; names come with the way they split.
macro_rules! fill_people {
    ($to:expr, $from:expr, $($field:ident)*) => {
        $(if $to.$field.is_empty() && !$from.$field.is_empty() {
            $to.$field.clone_from(&$from.$field);
            $to.names.$field.clone_from(&$from.names.$field);
        })*
    };
}
pub(crate) use fill_people;

impl Found {
    /// Takes from another layer what this one lacks.
    pub fn fill(&mut self, more: &Found) {
        fill_texts!(self, more, kind title language volume issue pages edition place issn date);
        fill_texts!(self, more, publisher journal isbn doi pmid url abstract_text);
        fill_people!(self, more, authors editors translators contributors);
    }
}

/// Combines layers, most trusted first: a field takes the first layer that has it. An abstract cut short
/// gives way to a longer one of another layer.
pub fn merge_found(layers: &[&Found]) -> Found {
    let mut out = Found::default();
    for layer in layers {
        out.fill(layer);
    }
    if let Some(cut) = out.abstract_text.as_deref().filter(|a| truncated(a)) {
        let kept = length(&untruncated(cut));
        let fuller = layers.iter().filter_map(|l| l.abstract_text.as_ref()).find(|a| !truncated(a) && length(a) > kept);
        if let Some(fuller) = fuller {
            out.abstract_text = Some(fuller.clone());
        }
    }
    out
}
