//! Notes written by the Kindle Highlights plugin (hadynz/obsidian-kindle-plugin).
//!
//! It marks a note with its book's id, title and author as `kindle-*` properties (older versions put
//! them inside `kindle-sync`), and finds it again by that id in its own folder, whatever the name of the
//! file. At a later sync it keeps every other property, and adds new highlights after the lines that end
//! with a `^ref-…` block ID. So a reference note can hold the highlights of a book and stay up to date,
//! as long as it stays in that folder and keeps its `kindle-*` properties and `^ref-…` IDs.

mod highlights;
mod same_book;

pub use highlights::add_kindle_highlights;
pub use same_book::{same_book, volume_of};

use logic::{front::PropertyValue, lang::tr};

use crate::{
    citekey::family_from_full_name,
    js::{re, trim},
    metadata::types::ReferenceData,
    names::{display_name, parse_name},
    text::as_text,
};

type Properties = [(String, PropertyValue)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindleBook {
    pub book_id: String,
    pub title: String,
    /// As Amazon writes it: "Nicole Forsgren PhD, Jez Humble, and Gene Kim".
    pub author: String,
}

/// The book a note was written for, if the Kindle plugin wrote it.
pub fn kindle_book(properties: &Properties) -> Option<KindleBook> {
    let get = |key: &str| properties.iter().find(|(k, _)| k == key).map(|(_, v)| as_text(v));
    let field = |name: &str| get(&format!("kindle-{name}")).unwrap_or_default();
    let [book_id, title, author] = match (get("kindle-bookId"), get("kindle-sync")) {
        (Some(id), _) => [id, field("title"), field("author")],
        (None, Some(nested)) => ["bookId", "title", "author"].map(|name| nested_field(&nested, name)),
        _ => return None,
    }
    .map(|s| trim(&s).to_string());
    (!book_id.is_empty()).then_some(KindleBook { book_id, title, author })
}

/// A field of `kindle-sync`, whose fields `logic::front` gives on one line: `bookId: B2, title: T`.
fn nested_field(line: &str, name: &str) -> String {
    // Only the plugin's own fields end a value: a title may hold ", " or ": ".
    let field =
        re!(r"(?:^|, )(bookId|title|author|asin|lastAnnotatedDate|bookImageUrl|highlightsCount|responseStatus): ");
    let mut fields = field.captures_iter(line).skip_while(|m| &m[1] != name).map(|m| m.get_match().range());
    let Some(own) = fields.next() else { return String::new() };
    line[own.end..fields.next().map_or(line.len(), |next| next.start)].to_string()
}

/// The Kindle plugin's own properties, in their order: `kindle-*`, `kindle-sync` included.
pub fn kindle_properties(properties: &Properties) -> Vec<(String, PropertyValue)> {
    properties.iter().filter(|(key, _)| key.starts_with("kindle-")).cloned().collect()
}

/// An author line as names in display order, without degrees. Amazon writes "Nicole Forsgren PhD, Jez
/// Humble, and Gene Kim"; `My Clippings.txt` and books sent to the device often have "Lewis, C. S." or
/// "Forsgren, Nicole;Humble, Jez". A line with ";" is cut there only, and one word before the only comma
/// is a family name.
pub fn kindle_authors(author: &str) -> Vec<String> {
    let line = trim(author);
    let inverted = re!(r"^[^\s,]+,\s*[^,]+$").is_match(line) && !re!(r"(?i)\s(?:and|&)\s").is_match(line);
    let names: Vec<&str> = if line.contains(';') {
        line.split(';').collect()
    } else if inverted {
        vec![line]
    } else {
        re!(r"(?i)\s*,\s*(?:and\s+)?|\s+and\s+|\s*&\s*").split(line).collect()
    };
    let degree = re!(concat!(
        r"(?i)^(?:dr\.?|prof\.?)\s+",
        r"|,?\s+(?:ph\.?\s?d\.?|d\.?\s?min\.?|m\.?d\.?|th\.?\s?d\.?|ed\.?\s?d\.?)$"
    ));
    let bare = |name: &str| trim(&degree.replace(&degree.replace(trim(name), ""), "")).to_string();
    let not_a_name = re!(r"(?i)^(?:ph\.?\s?d\.?|m\.?d\.?|jr\.?|sr\.?)$");
    let names = names.into_iter().map(bare).filter(|name| !name.is_empty() && !not_a_name.is_match(name));
    names.map(|name| if name.contains(',') { display_name(&parse_name(&name)) } else { name }).collect()
}

/// A source made from what the Kindle plugin knows, for a book no catalogue has.
pub fn from_kindle(book: &KindleBook) -> ReferenceData {
    let authors = kindle_authors(&book.author);
    ReferenceData {
        kind: "book".to_string(),
        title: book.title.clone(),
        family_names: authors.iter().map(|name| family_from_full_name(name)).collect(),
        authors,
        source: tr("the Kindle plugin", "l'extension Kindle").to_string(),
        ..ReferenceData::default()
    }
}
