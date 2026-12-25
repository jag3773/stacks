//! Books from Google Books, by ISBN. Often the only one with a description.

use serde_json::Value;

use super::{
    http::{SourceError, field, get_json, items, text},
    openlibrary::{date_and_year, whole_title},
    types::{ReferenceData, strip_tags},
};
use crate::{citekey::family_from_full_name, traits::Http};

pub fn parse_google_books(json: &Value, isbn: &str) -> Option<ReferenceData> {
    let volume = items(json, "items").first()?.get("volumeInfo")?;
    let authors: Vec<String> = items(volume, "authors").iter().filter_map(text).map(String::from).collect();
    let (date, year) = date_and_year(field(volume, "publishedDate"));
    Some(ReferenceData {
        kind: "book".to_string(),
        title: whole_title(volume)?,
        family_names: authors.iter().map(|a| family_from_full_name(a)).collect(),
        authors,
        date,
        year,
        publisher: field(volume, "publisher").map(String::from),
        abstract_text: field(volume, "description").and_then(strip_tags),
        language: field(volume, "language").map(String::from),
        isbn: Some(isbn.to_string()),
        source: "Google Books".to_string(),
        ..ReferenceData::default()
    })
}

pub async fn lookup_google_books(http: &dyn Http, isbn: &str) -> Result<Option<ReferenceData>, SourceError> {
    let url = format!("https://www.googleapis.com/books/v1/volumes?q=isbn:{isbn}");
    let json = get_json(http, &url, "application/json").await?;
    Ok(json.and_then(|json| parse_google_books(&json, isbn)))
}
