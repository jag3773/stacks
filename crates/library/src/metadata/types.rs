//! What a lookup gives: the metadata of a source in one shape, whichever service it came from.

use crate::{
    citekey::family_from_full_name,
    js::{collapse_space, re, trim},
    names::PersonName,
};

/// The metadata of a source. A field is filled only when the service has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReferenceData {
    /// "book", "article", "webpage"…
    pub kind: String,
    pub title: String,
    /// Display names, first name first. Only those who made the work, never translators or narrators.
    pub authors: Vec<String>,
    /// The family names a citekey uses: the authors', or the editors' when there is no author.
    pub family_names: Vec<String>,
    pub editors: Vec<String>,
    pub translators: Vec<String>,
    /// Other people credited, such as narrators.
    pub contributors: Vec<String>,
    pub names: SplitNames,
    pub place: Option<String>,
    pub volume: Option<String>,
    pub issue: Option<String>,
    pub pages: Option<String>,
    pub edition: Option<String>,
    pub series: Option<String>,
    pub issn: Option<String>,
    pub language: Option<String>,
    /// The day the web page was read, in ISO form.
    pub accessed: Option<String>,
    /// Publication date in ISO form: YYYY-MM-DD, YYYY-MM or YYYY.
    pub date: Option<String>,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub journal: Option<String>,
    pub isbn: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    /// The abstract; `abstract` is a word Rust keeps for itself.
    pub abstract_text: Option<String>,
    /// The PubMed number, when a page or record names one. For lookups; it is not written in the note.
    pub pmid: Option<String>,
    /// Where the data came from, for messages.
    pub source: String,
}

/// How names split, where the service says so (Crossref, Zotero): one entry for each name of the list, in
/// its order. A name without an entry is split by rule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitNames {
    pub authors: Vec<Option<PersonName>>,
    pub editors: Vec<Option<PersonName>>,
    pub translators: Vec<Option<PersonName>>,
    pub contributors: Vec<Option<PersonName>>,
}

/// Family names for a citekey: the authors', or the editors' when there is no author.
pub fn citekey_families(authors: &[String], editors: &[String]) -> Vec<String> {
    let people = if authors.is_empty() { editors } else { authors };
    people.iter().map(|name| family_from_full_name(name)).collect()
}

/// The first year from 1000 to 2099 in a text.
pub fn year_from(s: &str) -> Option<i32> {
    re!(r"\b(1\d{3}|20\d{2})\b").find(s)?.as_str().parse().ok()
}

/// Markup as plain text on one line; `None` when nothing is left.
pub fn strip_tags(html: &str) -> Option<String> {
    let text = re!(r"<[^>]+>")
        .replace_all(html, " ")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    Some(collapse_space(&text)).filter(|t| !t.is_empty())
}

/// A title and its subtitle, unless the title holds it already.
pub fn join_title(title: &str, subtitle: &str) -> String {
    let (title, subtitle) = (trim(title), trim(subtitle));
    if subtitle.is_empty() || title.to_lowercase().contains(&subtitle.to_lowercase()) {
        return title.to_string();
    }
    format!("{title}: {subtitle}")
}
