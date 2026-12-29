//! Goodreads' page of a book: what it shows, and better, the data it was drawn from.

use serde_json::Value;

use super::description;
use crate::{
    identifiers::canonical_isbn,
    metadata::{
        dates::{date_from_ms, parse_date},
        found::Found,
        html::{Page, html_to_text, script_text, sel},
        http::{field, items, parse_json},
    },
};

pub fn read(page: &Page) -> Found {
    let shown = Found {
        kind: Some("book".to_string()),
        title: page.line(sel!(r#"[data-testid="bookTitle"]"#)),
        abstract_text: description(
            page.first(sel!(r#"[data-testid="description"] .Formatted"#))
                .or_else(|| page.first(sel!(r#"[data-testid="description"]"#))),
        ),
        date: page.line(sel!(r#"[data-testid="publicationInfo"]"#)).and_then(|d| parse_date(&d)),
        ..Found::default()
    };
    let data = page.first(sel!("#__NEXT_DATA__")).and_then(|el| parse_json(&script_text(el)));
    let state = data.as_ref().and_then(|d| d.pointer("/props/pageProps/apolloState"));
    let mut found = state.and_then(from_state).unwrap_or_default();
    found.fill(&Found { authors: Vec::new(), ..shown });
    found
}

/// The book in the page's data, a table of objects that point at each other by key.
fn from_state(state: &Value) -> Option<Found> {
    let is_book = |(key, v): &(&String, &Value)| {
        key.starts_with("Book:") && v.get("details").is_some_and(Value::is_object) && field(v, "title").is_some()
    };
    let (_, book) = state.as_object()?.iter().find(is_book)?;
    let details = book.get("details")?;
    let name = |edge: &Value| field(state.get(edge.pointer("/node/__ref")?.as_str()?)?, "name").map(String::from);
    let is_author = |edge: &&Value| field(edge, "role").is_some_and(|role| role.to_lowercase().contains("author"));
    let others = items(book, "secondaryContributorEdges").iter().filter(is_author);
    Some(Found {
        title: field(book, "titleComplete").or_else(|| field(book, "title")).map(String::from),
        authors: book.get("primaryContributorEdge").into_iter().chain(others).filter_map(name).collect(),
        date: details.get("publicationTime").and_then(Value::as_f64).and_then(date_from_ms),
        publisher: field(details, "publisher").map(String::from),
        isbn: field(details, "isbn13").or_else(|| field(details, "isbn")).and_then(canonical_isbn),
        abstract_text: field(book, "description").and_then(html_to_text),
        ..Found::default()
    })
}
