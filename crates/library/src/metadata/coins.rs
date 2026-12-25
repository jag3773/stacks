//! COinS: the description of a work in the title of a `<span class="Z3988">`, which library catalogues,
//! repositories and some journals and blogs put in their pages.
//!
//! A page can also carry one for each work it cites (Wikipedia does), so a span is read as the page's own
//! description only when it is the only one.

use super::{
    dates::parse_date,
    found::{Found, length},
    html::{Page, sel, tidy},
};
use crate::{
    identifiers::canonical_isbn,
    js::{decode_uri_component, re, trim},
};

/// The kind of work an OpenURL genre stands for.
fn kind_of(genre: &str) -> Option<&'static str> {
    Some(match genre {
        "article" | "journal" | "issue" => "article",
        "preprint" | "proceeding" | "conference" => "paper",
        "book" => "book",
        "bookitem" => "chapter",
        "report" => "report",
        "document" | "unknown" => "document",
        "dissertation" => "thesis",
        _ => return None,
    })
}

/// The first `units` UTF-16 units of a text, as `s.slice(0, units)`; a character cut in two is left out.
fn start(s: &str, units: usize) -> &str {
    let mut left = units;
    let end = s.char_indices().find(|(_, c)| {
        let fits = c.len_utf16() <= left;
        left = left.saturating_sub(c.len_utf16());
        !fits
    });
    &s[..end.map_or(s.len(), |(i, _)| i)]
}

/// The decoded keys and values of a description. A repeated key (`rft.au`, `rft_id`) keeps every value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContextObject(Vec<(String, Vec<String>)>);

impl ContextObject {
    fn all(&self, key: &str) -> &[String] {
        self.0.iter().find(|(k, _)| k == key).map_or(&[], |(_, values)| values)
    }

    /// The first value of the first key that has one.
    fn one(&self, keys: &[&str]) -> Option<String> {
        keys.iter().find_map(|key| self.all(key).first()).cloned()
    }
}

pub fn parse_context_object(title: &str) -> ContextObject {
    let mut out = ContextObject::default();
    for pair in start(title, 20_000).split('&').take(200) {
        let Some((key, value)) = pair.split_once('=') else { continue };
        let decode = |s: &str| decode_uri_component(&s.replace('+', " "));
        let (Some(key), Some(value)) = (decode(key), decode(value)) else { continue };
        let key = trim(&key).to_lowercase();
        let Some(value) = tidy(start(&value, 4000)).filter(|_| !key.is_empty()) else { continue };
        match out.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, values)) if values.len() < 50 => values.push(value),
            Some(_) => {}
            None => out.0.push((key, vec![value])),
        }
    }
    out
}

/// "Last, First" in display order; any other name as it is.
pub(super) fn display_order(name: &str) -> String {
    match name.split_once(',') {
        Some((last, first)) if !last.is_empty() && !first.is_empty() && !first.contains(',') => {
            format!("{} {}", trim(first), trim(last))
        }
        _ => name.to_string(),
    }
}

/// "12-34", or "12" for a single page.
pub(super) fn page_range(first: Option<String>, last: Option<String>) -> Option<String> {
    let first = first?;
    Some(match last {
        Some(last) if last != first => format!("{first}-{last}"),
        _ => first,
    })
}

/// What a description says about its work.
pub fn found_from_context_object(co: &ContextObject) -> Found {
    let one = |keys: &[&str]| co.one(keys);
    let ids = co.all("rft_id");
    let id = |re: &regex::Regex| ids.iter().find_map(|i| Some(re.captures(i)?[1].to_string()));
    let genre = one(&["rft.genre"]).map(|g| g.to_lowercase());
    let format = one(&["rft_val_fmt"]).unwrap_or_default().to_lowercase();
    let is_book = genre.as_deref() == Some("book") || genre.is_none() && format.ends_with(":book");
    let is_chapter = genre.as_deref() == Some("bookitem");
    let from_format = || match format.rsplit_once(':')?.1 {
        "book" if is_book => Some("book"),
        "journal" => Some("article"),
        "dissertation" => Some("thesis"),
        _ => None,
    };
    // Whole names, or the family name of the first author with the given one.
    let mut authors = co.all("rft.au").to_vec();
    if authors.is_empty() {
        authors = co.all("rft.creator").to_vec();
    }
    if let (true, Some(last)) = (authors.is_empty(), one(&["rft.aulast"])) {
        let first = one(&["rft.aufirst", "rft.auinit"]);
        authors = vec![first.map_or_else(|| last.clone(), |first| format!("{first} {last}"))];
    }
    let web = ids.iter().find(|i| re!(r"(?i)^https?://").is_match(i) && !re!(r"(?i)doi\.org/").is_match(i));
    Found {
        kind: genre.as_deref().and_then(kind_of).or_else(from_format).map(String::from),
        // The title of a chapter is "atitle", that of a book "btitle" or "title".
        title: one(if is_book { &["rft.btitle", "rft.title"] } else { &["rft.atitle", "rft.title", "rft.btitle"] }),
        authors: authors.iter().map(|a| display_order(a)).collect(),
        date: one(&["rft.date"]).and_then(|d| parse_date(&d)),
        journal: match (is_book, is_chapter) {
            (true, _) => None,
            (_, true) => one(&["rft.btitle"]),
            _ => one(&["rft.jtitle", "rft.stitle", "rft.title"]),
        },
        publisher: one(&["rft.pub", "rft.publisher", "rft.inst"]),
        place: one(&["rft.place"]),
        volume: one(&["rft.volume"]),
        issue: one(&["rft.issue"]),
        pages: one(&["rft.pages"]).or_else(|| page_range(one(&["rft.spage"]), one(&["rft.epage"]))),
        edition: one(&["rft.edition"]),
        issn: one(&["rft.issn", "rft.eissn"]),
        isbn: [one(&["rft.isbn"]), id(re!(r"(?i)^urn:isbn:(\S+)$"))].iter().flatten().find_map(|v| canonical_isbn(v)),
        doi: id(re!(r"(?i)^(?:info:doi/|https?://(?:dx\.)?doi\.org/|doi:)(10\.\S+)$")),
        pmid: id(re!(r"(?i)^(?:info:pmid/|pmid:)(\d{1,9})$")),
        url: web.cloned().or_else(|| one(&["rft.identifier"]).filter(|i| re!(r"^https?://\S+$").is_match(i))),
        language: one(&["rft.language"]),
        abstract_text: one(&["rft.description"]),
        ..Found::default()
    }
}

/// The descriptions in a page, `max` spans at most.
pub fn read_coins(page: &Page, max: usize) -> Vec<ContextObject> {
    let spans = page.all(sel!("span.Z3988[title]")).take(max);
    spans.map(|el| parse_context_object(el.attr("title").unwrap_or_default())).filter(|co| !co.0.is_empty()).collect()
}

fn words(s: &str) -> String {
    re!(r"[^\p{L}\p{N}]+").replace_all(&s.to_lowercase(), " ").trim().to_string()
}

/// The description of the page itself: its only span. When the page has a title, that of the span must
/// match it (one holds the other), so that a lone citation is not taken for the page.
pub fn coins_layer(page: &Page, page_title: Option<&str>) -> Found {
    let all = read_coins(page, 2);
    let [only] = all.as_slice() else { return Found::default() };
    let found = found_from_context_object(only);
    let Some(title) = &found.title else { return Found::default() };
    let (a, b) = (words(title), words(page_title.unwrap_or_default()));
    let holds = |whole: &str, part: &str| length(part) >= 8 && whole.contains(part);
    if b.is_empty() || a == b || holds(&b, &a) || holds(&a, &b) { found } else { Found::default() }
}
