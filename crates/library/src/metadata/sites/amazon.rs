//! Amazon's page of a book.

use scraper::Selector;

use super::description;
use crate::{
    identifiers::canonical_isbn,
    js::{re, trim},
    metadata::{
        dates::parse_date,
        found::Found,
        html::{Page, line, sel},
    },
};

/// "Label : value" rows, their labels in lower case.
fn labelled_rows(page: &Page, rows: &Selector, label: &Selector) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for row in page.all(rows).take(200) {
        let written = row.select(label).next().and_then(line);
        let (Some(full), Some(label)) = (line(row), written) else { continue };
        let Some((_, value)) = full.split_once(&label) else { continue };
        let key = trim(&re!(r"[:\s]+$").replace(&label, "")).to_lowercase();
        let value = trim(&re!(r"^[\s:]+").replace(value, "")).to_string();
        if !key.is_empty() && !value.is_empty() && out.iter().all(|(k, _)| *k != key) {
            out.push((key, value));
        }
    }
    out
}

pub fn read(page: &Page) -> Found {
    let title = page.line(sel!("#productTitle")).or_else(|| page.line(sel!("#ebooksProductTitle")));
    // Each person of the byline, with a role such as "Translator"; none for most authors.
    let mut people: Vec<(String, String)> = Vec::new();
    for el in page.all(sel!("#bylineInfo .author")).take(200) {
        let text = |selector| el.select(selector).next().and_then(line);
        let Some(name) = text(sel!("a.a-link-normal")).or_else(|| text(sel!("a"))) else { continue };
        let name = re!(r"\s*\([^)]*\)\s*$").replace(&name, "");
        let name = re!(r",\s*$").replace(&name, "").to_string();
        if !name.is_empty() {
            let role = text(sel!(".contribution")).unwrap_or_default().replace(['(', ')'], "");
            people.push((name, trim(&role).to_lowercase()));
        }
    }
    let with_role =
        |fits: &dyn Fn(&str) -> bool| people.iter().filter(|(_, r)| fits(r)).map(|(n, _)| n.clone()).collect();
    let is_known = |role: &str| ["author", "editor", "translator"].iter().any(|known| role.contains(known));

    let details = labelled_rows(page, sel!("#detailBullets_feature_div li"), sel!(".a-text-bold"));
    let detail = |label: &str| details.iter().find(|(k, _)| k == label).map(|(_, v)| v.clone());
    // Older pages write "Publisher : Ballantine Books; 1st edition (May 4, 2021)".
    let publisher_row = detail("publisher");
    let publisher = publisher_row.as_deref().map(|row| {
        let name = row.split(';').next().unwrap_or(row);
        trim(&re!(r"\s*\([^)]*\)\s*$").replace(name, "")).to_string()
    });
    let publisher_date = || Some(re!(r"\(([^)]*\d{4}[^)]*)\)").captures(publisher_row.as_deref()?)?[1].to_string());

    let isbn = page
        .line(sel!("#rpi-attribute-book_details-isbn13 .rpi-attribute-value"))
        .or_else(|| detail("isbn-13"))
        .or_else(|| detail("isbn-10"))
        .or_else(|| page.line(sel!("#rpi-attribute-book_details-isbn10 .rpi-attribute-value")))
        .and_then(|isbn| canonical_isbn(&isbn));
    let is_book = isbn.is_some() || page.first(sel!(r#"[id^="rpi-attribute-book_details"]"#)).is_some();
    let date = page
        .line(sel!("#rpi-attribute-book_details-publication_date .rpi-attribute-value"))
        .or_else(|| detail("publication date"))
        .or_else(publisher_date);
    let format =
        re!(r"(?i)(?:\s*[(\[](?:Paperback|Hardcover|Kindle Edition|Mass Market Paperback|Audio CD|eBook)[)\]])+$");
    Found {
        kind: is_book.then(|| "book".to_string()),
        title: title.map(|t| format.replace(&t, "").to_string()).filter(|t| !t.is_empty()),
        // Without an author in the byline, the layers after this one may have one.
        authors: with_role(&|role| role.is_empty() || role.contains("author")),
        editors: with_role(&|role| role.contains("editor")),
        translators: with_role(&|role| role.contains("translator")),
        contributors: with_role(&|role| !role.is_empty() && !is_known(role)),
        date: date.and_then(|d| parse_date(&d)),
        publisher: publisher.filter(|p| !p.is_empty()),
        isbn,
        abstract_text: description(page.first(sel!("#bookDescription_feature_div .a-expander-content")))
            .or_else(|| description(page.first(sel!("#productDescription")))),
        ..Found::default()
    }
}
