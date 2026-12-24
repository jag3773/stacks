//! Books from Open Library: by ISBN, and by title and author when nothing gives the ISBN.

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;
use url::form_urlencoded;

use super::{
    dates::{parse_date, year_of},
    found::truncated,
    http::{SourceError, field, get_json, items, text},
    types::{ReferenceData, join_title, year_from},
};
use crate::{
    citekey::family_from_full_name,
    identifiers::canonical_isbn,
    js::{re, trim},
    traits::Http,
};

/// The title and subtitle of a record, together; `None` without a title.
pub(super) fn whole_title(record: &Value) -> Option<String> {
    Some(join_title(field(record, "title")?, field(record, "subtitle").unwrap_or_default()))
}

/// A date as a catalogue writes it, and its year.
pub(super) fn date_and_year(written: Option<&str>) -> (Option<String>, Option<i32>) {
    let date = written.and_then(parse_date);
    let year = date.as_deref().and_then(year_of).or_else(|| year_from(written?));
    (date, year)
}

pub fn parse_open_library(json: &Value, isbn: &str) -> Option<ReferenceData> {
    let book = json.get(format!("ISBN:{isbn}"))?;
    let names = |key| items(book, key).iter().filter_map(|x| field(x, "name")).map(String::from);
    let authors: Vec<String> = names("authors").collect();
    let (date, year) = date_and_year(field(book, "publish_date"));
    Some(ReferenceData {
        kind: "book".to_string(),
        title: whole_title(book)?,
        family_names: authors.iter().map(|a| family_from_full_name(a)).collect(),
        authors,
        date,
        year,
        publisher: names("publishers").next(),
        place: names("publish_places").next(),
        isbn: Some(isbn.to_string()),
        source: "Open Library".to_string(),
        ..ReferenceData::default()
    })
}

pub async fn lookup_open_library(http: &dyn Http, isbn: &str) -> Result<Option<ReferenceData>, SourceError> {
    let url = format!("https://openlibrary.org/api/books?bibkeys=ISBN:{isbn}&format=json&jscmd=data");
    let json = get_json(http, &url, "application/json").await?;
    Ok(json.and_then(|json| parse_open_library(&json, isbn)))
}

/// A title to compare: no accents, lower case, one space for punctuation.
fn comparable(title: &str) -> String {
    let plain: String = title.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    re!(r"[^\p{L}\p{N}]+").replace_all(&plain.to_lowercase(), " ").trim().to_string()
}

/// A title as a catalogue may have it, and whether its end is missing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchableTitle {
    pub text: String,
    pub cut: bool,
}

/// Drops from a title the name of a site (" | Goodreads"), the author ("by …") when it is `family`, and a
/// word cut short by "…".
pub fn searchable_title(title: &str, family: &str) -> SearchableTitle {
    let mut t = trim(&re!(r"\s+\|\s+[^|]*$").replace(title, "")).to_string();
    let cut = truncated(&t);
    if cut {
        // "a word ..." loses only its space: the word before it is whole.
        let left = re!(r"(…|\.\.\.)\s*$").replace(&t, "").into_owned();
        t = trim(&re!(r"\s*\S*$").replace(&left, "")).to_string();
    }
    if let Some(m) = re!(r"(?i)\s+by\s+([^:]+)$").captures(&t)
        && !family.is_empty()
        && comparable(&m[1]).split(' ').any(|word| word == comparable(family))
    {
        t = trim(&t[..t.len() - m[0].len()]).to_string();
    }
    SearchableTitle { text: t, cut }
}

/// The part of a title before its subtitle.
fn main_title(t: &str) -> &str {
    re!(r"\s*:\s+").splitn(t, 2).next().unwrap_or(t)
}

/// The ISBN of the search result that is this book: an author has this family name, and the title is the
/// same up to its subtitle, or starts with a title that is cut short. `None` when there is any doubt.
pub fn pick_search_match(docs: &[Value], title: &str, family: &str) -> Option<String> {
    let SearchableTitle { text: wanted, cut } = searchable_title(title, family);
    let whole = comparable(&wanted);
    let main = comparable(main_title(&wanted));
    let family = comparable(family);
    docs.iter().find_map(|d| {
        let by_author = |name: &Value| text(name).is_some_and(|n| comparable(&family_from_full_name(n)) == family);
        if !items(d, "author_name").iter().any(by_author) {
            return None;
        }
        let full = comparable(&whole_title(d)?);
        // A title cut inside its subtitle still has the whole main title.
        let same = if cut && main == whole {
            full.starts_with(&whole)
        } else {
            comparable(field(d, "title")?) == main || full == whole
        };
        same.then(|| items(d, "isbn").iter().find_map(|isbn| canonical_isbn(text(isbn)?)))?
    })
}

/// The ISBN of a book, from its title and the family name of an author.
pub async fn search_open_library(http: &dyn Http, title: &str, family: &str) -> Result<Option<String>, SourceError> {
    let wanted = searchable_title(title, family).text;
    if wanted.is_empty() || family.is_empty() {
        return Ok(None);
    }
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs([("title", main_title(&wanted)), ("author", family), ("limit", "10")])
        .append_pair("fields", "title,subtitle,author_name,isbn")
        .finish();
    let json = get_json(http, &format!("https://openlibrary.org/search.json?{query}"), "application/json").await?;
    Ok(json.and_then(|json| pick_search_match(items(&json, "docs"), title, family)))
}
