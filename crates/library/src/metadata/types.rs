use crate::{
    citekey::family_from_full_name,
    js::{collapse_space, re, trim},
    names::PersonName,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReferenceData {
    pub kind: String,
    pub title: String,
    pub authors: Vec<String>,
    pub family_names: Vec<String>,
    pub editors: Vec<String>,
    pub translators: Vec<String>,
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
    pub accessed: Option<String>,
    pub date: Option<String>,
    pub year: Option<i32>,
    pub publisher: Option<String>,
    pub journal: Option<String>,
    pub isbn: Option<String>,
    pub doi: Option<String>,
    pub url: Option<String>,
    pub abstract_text: Option<String>,
    pub pmid: Option<String>,
    pub source: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitNames {
    pub authors: Vec<Option<PersonName>>,
    pub editors: Vec<Option<PersonName>>,
    pub translators: Vec<Option<PersonName>>,
    pub contributors: Vec<Option<PersonName>>,
}

pub fn citekey_families(authors: &[String], editors: &[String]) -> Vec<String> {
    let people = if authors.is_empty() { editors } else { authors };
    people.iter().map(|name| family_from_full_name(name)).collect()
}

pub fn year_from(s: &str) -> Option<i32> {
    re!(r"\b(1\d{3}|20\d{2})\b").find(s)?.as_str().parse().ok()
}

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

pub fn join_title(title: &str, subtitle: &str) -> String {
    let (title, subtitle) = (trim(title), trim(subtitle));
    if subtitle.is_empty() || title.to_lowercase().contains(&subtitle.to_lowercase()) {
        return title.to_string();
    }
    format!("{title}: {subtitle}")
}
