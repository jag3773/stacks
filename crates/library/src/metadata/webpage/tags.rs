//! The standard tags of a page: Highwire (`citation_*`, which Google Scholar reads), Dublin Core, PRISM,
//! Open Graph and plain HTML, as Zotero's Embedded Metadata translator reads them; and bylines.

use std::collections::HashMap;

use scraper::{ElementRef, Selector};

use crate::{
    identifiers::canonical_isbn,
    js::{re, trim},
    metadata::{
        coins::{display_order, page_range},
        dates::parse_date,
        found::{Found, length},
        html::{Page, element_text, sel, tidy},
        http::web_url,
    },
};

/// The most `<meta>` tags read, and the most of one name: far more than a real page has.
pub const MAX_TAGS: usize = 2000;
pub const MAX_PER_KEY: usize = 50;

/// The contents of the `<meta>` tags by their name, property or itemprop, in lower case.
pub fn read_meta(page: &Page) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for tag in page.all(sel!("meta")).take(MAX_TAGS) {
        let key = tag.attr("name").or_else(|| tag.attr("property")).or_else(|| tag.attr("itemprop"));
        let (Some(key), Some(content)) = (key.filter(|k| !k.is_empty()), tag.attr("content")) else { continue };
        let values = out.entry(key.to_lowercase()).or_default();
        if values.len() < MAX_PER_KEY {
            values.push(content.to_string());
        }
    }
    out
}

pub(super) fn layer(page: &Page) -> Found {
    let meta = read_meta(page);
    let values = |key: &str| meta.get(key).into_iter().flatten().filter_map(|v| tidy(v));
    let one = |keys: &[&str]| keys.iter().find_map(|key| values(key).next());
    let many = |keys: &[&str]| -> Vec<String> {
        let names = |key: &&str| values(key).filter(|v| !re!("^https?://").is_match(v)).collect::<Vec<_>>();
        keys.iter().map(names).find(|names| !names.is_empty()).unwrap_or_default()
    };
    let mut authors = many(&[
        "citation_author",
        "dc.creator",
        "dcterms.creator",
        "author",
        "article:author",
        "book:author",
        "parsely-author",
        "sailthru.author",
    ]);
    if authors.is_empty() {
        authors = bylines(page);
    }
    let journal = one(&["citation_journal_title"]);
    let is_article = journal.is_some() || one(&["og:type"]).is_some_and(|t| t.eq_ignore_ascii_case("article"));
    let site = one(&["og:site_name", "application-name"]);
    let page_title = || {
        let title = tidy(&element_text(page.first(sel!("title"))?))?;
        Some(strip_site(&title, site.as_deref()).to_string())
    };
    let date = one(&[
        "citation_publication_date",
        "citation_date",
        "citation_online_date",
        "dc.date",
        "dcterms.issued",
        "dcterms.date",
        "dc.date.issued",
        "prism.publicationdate",
        "article:published_time",
        "book:release_date",
        "date",
        "datepublished",
        "pubdate",
        "uploaddate",
    ]);
    let doi = one(&["citation_doi", "prism.doi", "dc.identifier", "dcterms.identifier"]).and_then(|d| {
        let bare = re!(r"(?i)^(doi:\s*|https?://(dx\.)?doi\.org/)").replace(&d, "");
        Some(re!(r"^10\.\S+").find(&bare)?.as_str().to_string())
    });
    Found {
        // Highwire's journal tag, or Open Graph's "article", which news and blogs use.
        kind: is_article.then(|| "article".to_string()),
        title: one(&["citation_title", "dc.title", "dcterms.title", "og:title", "twitter:title"]).or_else(page_title),
        // Highwire and Dublin Core write "Last, First".
        authors: authors.iter().map(|a| display_order(a)).collect(),
        date: date.or_else(|| time_element(page)).and_then(|d| parse_date(&d)),
        journal: journal
            .or_else(|| one(&["citation_conference_title", "prism.publicationname"]))
            .or_else(|| site.clone()),
        publisher: one(&["citation_publisher", "dc.publisher", "dcterms.publisher"]),
        isbn: ["citation_isbn", "book:isbn", "books:isbn"].iter().find_map(|key| canonical_isbn(&one(&[key])?)),
        doi,
        pmid: one(&["citation_pmid"])
            .and_then(|id| Some(re!(r"(?i)^(?:pmid:?\s*)?(\d{1,9})$").captures(&id)?[1].to_string())),
        url: one(&["og:url"]).filter(|u| web_url(u).is_some()),
        volume: one(&["citation_volume", "prism.volume"]),
        issue: one(&["citation_issue", "prism.number"]),
        pages: page_range(
            one(&["citation_firstpage", "prism.startingpage"]),
            one(&["citation_lastpage", "prism.endingpage"]),
        ),
        issn: one(&["citation_issn", "prism.issn", "prism.eissn"]),
        language: one(&["citation_language", "dc.language", "dcterms.language"]),
        editors: many(&["citation_editor"]),
        abstract_text: one(&[
            "citation_abstract",
            "dc.description",
            "dcterms.abstract",
            "description",
            "og:description",
            "twitter:description",
        ]),
        ..Found::default()
    }
}

/// The most elements looked at for each way of naming authors.
const MAX_BYLINES: usize = 100;

/// Authors written in the page itself, when no tag names them: microdata (as on YouTube), links with
/// `rel="author"`, links to an author's page, then links in a byline. The last two are guesses: they are
/// looked for inside `<article>`, away from the links to other articles, and must look like names.
fn bylines(page: &Page) -> Vec<String> {
    let article = page.first(sel!("article"));
    let text = |el: ElementRef| tidy(&element_text(el));
    let in_page = |selector: &Selector| page.all(selector).take(MAX_BYLINES).map(text).collect::<Vec<_>>();
    let in_article = |selector: &Selector| match article {
        Some(article) => article.select(selector).take(MAX_BYLINES).map(text).collect(),
        None => in_page(selector),
    };
    let microdata = || {
        let name = |el: ElementRef| {
            let own = el.attr("itemprop").is_some_and(|p| p.split_ascii_whitespace().any(|word| word == "name"));
            let inner = || el.select(sel!(r#"[itemprop~="name"]"#)).next();
            let el = if own { el } else { inner().unwrap_or(el) };
            el.attr("content").map_or_else(|| text(el), tidy)
        };
        page.all(sel!(r#"[itemprop~="author"]"#)).take(MAX_BYLINES).map(name).collect::<Vec<_>>()
    };
    let named = |found: Vec<Option<String>>, is_guess: bool| {
        // A capital, a few words, no punctuation of a sentence.
        let person = re!(r"^\p{Lu}[\p{L}.'’-]*(?: [\p{L}.'’-]+){0,4}$");
        let mut names: Vec<String> = Vec::new();
        for name in found.into_iter().flatten().filter(|n| length(n) <= 80 && !re!("^https?://").is_match(n)) {
            if (!is_guess || person.is_match(&name)) && !names.contains(&name) {
                names.push(name);
            }
        }
        names.truncate(10);
        Some(names).filter(|names| !names.is_empty())
    };
    named(microdata(), false)
        .or_else(|| named(in_page(sel!(r#"a[rel~="author"]"#)), false))
        .or_else(|| named(in_article(sel!(r#"a[href*="/author/"], a[href*="/authors/"]"#)), true))
        .or_else(|| named(in_article(sel!(r#"[class*="byline"] a[href]"#)), true))
        .unwrap_or_default()
}

/// The first date in the article that is written for machines: the last resort.
fn time_element(page: &Page) -> Option<String> {
    let time = sel!("time[datetime]");
    let first = match page.first(sel!("article")) {
        Some(article) => article.select(time).next(),
        None => page.first(time),
    };
    first?.attr("datetime").map(String::from)
}

/// "Article | Site" is "Article" when Site is the name of the site.
fn strip_site<'a>(title: &'a str, site: Option<&str>) -> &'a str {
    let parts = re!(r"^(.*\S)\s+[|\-–—·:]\s+(.+)$").captures(title);
    match (parts, site) {
        (Some(m), Some(site)) if trim(&m[2]).to_lowercase() == site.to_lowercase() => {
            m.get(1).map_or(title, |t| t.as_str())
        }
        _ => title,
    }
}
