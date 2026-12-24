//! The schema.org data of a page, in `<script type="application/ld+json">`: the richest source on most
//! sites.

mod item;

use item::{MAX_PEOPLE, from_item, list, plain, types};
use serde_json::{Map, Value};

use super::{
    found::Found,
    html::{Page, script_text, sel},
    http::parse_json,
};
use crate::js::re;

type Obj = Map<String, Value>;

/// Every object of the page's JSON-LD that has a type, whether in a list or a graph.
pub fn json_ld_objects(page: &Page) -> Vec<Obj> {
    fn visit(v: &Value, depth: usize, out: &mut Vec<Obj>) {
        if depth > 4 {
            return;
        }
        for x in list(Some(v)).iter().filter_map(Value::as_object) {
            if out.len() >= 500 {
                return;
            }
            if let Some(graph) = x.get("@graph") {
                visit(graph, depth + 1, out);
            }
            if x.get("@type").is_some_and(|t| !t.is_null()) {
                out.push(x.clone());
            }
        }
    }
    let mut out = Vec::new();
    for script in page.all(sel!(r#"script[type="application/ld+json"]"#)).take(50) {
        // A broken block doesn't stop the others.
        if let Some(v) = parse_json(&script_text(script)) {
            visit(&v, 0, &mut out);
        }
    }
    out
}

/// The kind of work a schema.org type stands for, the most specific ones first. A `WebPage` says nothing
/// about its kind, but some sites give an article's date only there; `None` leaves the kind to the tags.
fn rank(kind: &str) -> Option<(usize, Option<&'static str>)> {
    let news = re!(concat!(
        "^(Article|NewsArticle|ReportageNewsArticle|AnalysisNewsArticle|BlogPosting|SocialMediaPosting|TechArticle",
        "|Report|LiveBlogPosting|OpinionNewsArticle)$"
    ));
    Some(match kind {
        "ScholarlyArticle" => (0, Some("article")),
        "Book" | "Audiobook" => (1, Some("book")),
        kind if news.is_match(kind) => (2, Some("article")),
        "SoftwareSourceCode" | "SoftwareApplication" => (3, Some("software")),
        "VideoObject" | "Movie" | "TVEpisode" => (4, Some("video")),
        "Thesis" => (5, Some("thesis")),
        "Chapter" => (6, Some("chapter")),
        "CreativeWork" | "Dataset" | "PodcastEpisode" => (7, Some("webpage")),
        "WebPage" | "ItemPage" | "AboutPage" => (8, None),
        _ => return None,
    })
}

/// How far an item's authors can be trusted: people written in place, before references, which some site
/// plugins point at the account that posted, often "admin".
fn author_score(o: &Obj) -> usize {
    let authors = list(item::either(o, "author", "creator"));
    let written = |a: &Value| match a {
        Value::Object(person) => person.contains_key("@type") && plain(person.get("name")).is_some(),
        other => other.is_string(),
    };
    if authors.is_empty() { 0 } else { 1 + usize::from(authors.iter().any(written)) }
}

/// The page's main work: the item of the most specific kind, and of several the first that names its
/// authors best.
fn primary(objects: &[Obj]) -> Option<(&Obj, Option<&'static str>)> {
    let ranked = |o: &Obj| types(o).filter_map(rank).min_by_key(|(rank, _)| *rank);
    let best = objects.iter().enumerate().filter_map(|(i, o)| Some((ranked(o)?, author_score(o), i, o)));
    let ((_, kind), _, _, o) = best.min_by_key(|((rank, _), score, i, _)| (*rank, std::cmp::Reverse(*score), *i))?;
    Some((o, kind))
}

/// An item whose references to people and organizations (`{"@id": …}`) are replaced by what they name.
/// One level only, so that a cycle cannot loop.
fn resolve(item: &Obj, objects: &[Obj]) -> Obj {
    let target = |id: &str| objects.iter().rfind(|o| o.get("@id").and_then(Value::as_str) == Some(id));
    let resolved = |v: &Value| {
        let known =
            v.as_object().filter(|o| plain(o.get("name")).is_none()).and_then(|o| target(o.get("@id")?.as_str()?));
        known.map_or_else(|| v.clone(), |o| Value::Object(o.clone()))
    };
    let mut out = item.clone();
    for key in ["author", "creator", "editor", "translator", "publisher", "isPartOf"] {
        if let Some(v) = out.get_mut(key) {
            *v = Value::Array(list(Some(v)).iter().take(MAX_PEOPLE).map(resolved).collect());
        }
    }
    out
}

/// The main work of the page's JSON-LD. The edition of a book (`workExample`) gives what the work lacks,
/// such as its ISBN and date, and a store's `Product` of the same name gives the rest.
pub fn read_json_ld(page: &Page) -> Found {
    let objects = json_ld_objects(page);
    let Some((item, kind)) = primary(&objects) else { return Found::default() };
    let main = resolve(item, &objects);
    let mut found = Found { kind: kind.map(String::from), ..from_item(&main) };
    let name = plain(main.get("name"));
    let editions = list(main.get("workExample")).iter().filter_map(Value::as_object).take(100);
    let products = objects.iter().filter(|o| types(o).any(|t| t == "Product") && plain(o.get("name")) == name);
    for extra in editions.chain(products) {
        found.fill(&from_item(extra));
    }
    if kind == Some("webpage") && found.isbn.is_some() {
        found.kind = Some("book".to_string());
    }
    found
}
