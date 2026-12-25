//! One schema.org object, read as a work.

use std::slice;

use serde_json::Value;

use super::Obj;
use crate::{
    identifiers::canonical_isbn,
    js::{re, trim},
    metadata::{
        coins::page_range,
        dates::parse_date,
        found::Found,
        html::{html_to_text, tidy},
        types::SplitNames,
    },
    names::{PersonName, display_name, parse_name},
    text::json_text,
};

/// The most people read from one list. The longest known author lists have about five thousand.
pub const MAX_PEOPLE: usize = 10_000;

/// schema.org gives one value or a list of them.
pub fn list(v: Option<&Value>) -> &[Value] {
    match v {
        None | Some(Value::Null) => &[],
        Some(Value::Array(items)) => items,
        Some(one) => slice::from_ref(one),
    }
}

/// The first of two fields that is there.
pub fn either<'a>(o: &'a Obj, first: &str, second: &str) -> Option<&'a Value> {
    o.get(first).filter(|v| !v.is_null()).or_else(|| o.get(second))
}

/// A value as text: schema.org allows a text, a number, or an object with a name or an `@value`.
pub fn plain(v: Option<&Value>) -> Option<String> {
    let filled = |v: &Value| v.as_str().map(trim).filter(|s| !s.is_empty()).map(String::from);
    list(v).iter().find_map(|x| match x {
        Value::String(_) => filled(x),
        Value::Number(_) => Some(json_text(x)),
        Value::Object(o) => either(o, "@value", "name").and_then(filled),
        _ => None,
    })
}

/// The types of an object, without the address of their vocabulary.
pub fn types(o: &Obj) -> impl Iterator<Item = &str> {
    list(o.get("@type")).iter().filter_map(Value::as_str).map(|t| t.rsplit(['/', '#']).next().unwrap_or(t))
}

/// Values are often escaped, or hold markup.
fn clean(s: &str) -> Option<String> {
    if s.contains(['<', '&']) { html_to_text(s) } else { tidy(s) }
}

/// People as the page writes them: given and family names stay apart, an organization stays whole.
fn people(v: Option<&Value>) -> Vec<PersonName> {
    let name = |p: &Value| match p {
        Value::String(s) => Some(parse_name(&clean(s)?)),
        Value::Object(o) => {
            let part = |key| clean(&plain(o.get(key))?);
            let organization = re!("Organization$|^(Corporation|NGO|Consortium|Project)$");
            match (part("name"), part("familyName")) {
                (Some(name), _) if types(o).any(|t| organization.is_match(t)) => Some(PersonName::literal(&name)),
                (_, family @ Some(_)) => Some(PersonName { given: part("givenName"), family, ..PersonName::default() }),
                (name, None) => Some(parse_name(&name?)),
            }
        }
        _ => None,
    };
    let is_person = |n: &PersonName| {
        let display = display_name(n);
        !display.is_empty() && !re!("^https?://").is_match(&display)
    };
    list(v).iter().take(MAX_PEOPLE).filter_map(name).filter(is_person).collect()
}

/// A store's barcode is an ISBN only when it starts as one.
fn isbn_of(o: &Obj) -> Option<String> {
    ["isbn", "gtin13", "gtin", "isbn13"]
        .iter()
        .filter_map(|key| canonical_isbn(&plain(o.get(*key))?))
        .find(|isbn| isbn.starts_with("978") || isbn.starts_with("979"))
}

fn doi_of(o: &Obj) -> Option<String> {
    let ids = list(o.get("identifier")).iter().chain(list(o.get("sameAs"))).chain(o.get("@id"));
    ids.filter_map(|v| match v {
        Value::Object(id) => plain(id.get("value")).or_else(|| plain(id.get("@value"))),
        other => other.as_str().map(String::from),
    })
    .find_map(|s| Some(re!(r"\b(10\.\d{4,9}/\S+)").captures(&s)?[1].to_string()))
}

pub fn from_item(o: &Obj) -> Found {
    let one = |keys: &[&str]| keys.iter().find_map(|key| plain(o.get(*key)));
    let cleaned = |keys: &[&str]| clean(&one(keys)?);
    let [authors, editors, translators] =
        [either(o, "author", "creator"), o.get("editor"), o.get("translator")].map(people);
    let shown = |people: &[PersonName]| people.iter().map(display_name).collect();
    let split = |people: Vec<PersonName>| people.into_iter().map(Some).collect();
    Found {
        title: cleaned(&["name", "headline"]),
        authors: shown(&authors),
        editors: shown(&editors),
        translators: shown(&translators),
        names: SplitNames {
            authors: split(authors),
            editors: split(editors),
            translators: split(translators),
            contributors: Vec::new(),
        },
        language: one(&["inLanguage"]),
        edition: one(&["bookEdition"]),
        volume: one(&["volumeNumber"]),
        issue: one(&["issueNumber"]),
        pages: one(&["pagination"]).or_else(|| page_range(one(&["pageStart"]), one(&["pageEnd"]))),
        issn: one(&["issn"]),
        date: one(&["datePublished", "dateCreated", "releasedate", "uploadDate", "copyrightYear"])
            .and_then(|d| parse_date(&d)),
        publisher: cleaned(&["publisher"]),
        journal: list(o.get("isPartOf"))
            .iter()
            .find_map(Value::as_object)
            .and_then(|part| clean(&plain(part.get("name"))?)),
        isbn: isbn_of(o),
        doi: doi_of(o),
        url: one(&["url"]),
        abstract_text: cleaned(&["abstract", "description"]),
        ..Found::default()
    }
}
