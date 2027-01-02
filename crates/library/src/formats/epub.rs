use std::collections::{HashMap, HashSet};

use super::{
    FileInfo, MAX_TEXT,
    archive::Archive,
    identifier_from,
    markup::{Element, attribute, elements, first_text, markup_text, one_line},
    refused, unique,
};
use crate::{
    js::{decode_uri_component, re},
    traits::LibraryError,
};

const FIRST_PAGES: usize = 10;
const LAST_PAGES: usize = 3;

fn is_not_author(role: &str) -> bool {
    re!("(?i)^(edt|trl|bkp|ill|nrt|pbl|ctb|com|adp|ann|aui|aft|dsr|cov|pfr|red|mrk)$").is_match(role)
}

fn package_of(archive: &mut Archive) -> Result<(String, String), LibraryError> {
    let not_epub = || refused("not an EPUB: no package document", "ce n'est pas un EPUB : il n'a pas de fichier OPF");
    let container = archive.text("META-INF/container.xml")?.unwrap_or_default();
    let root = elements(&container, "rootfile").first().and_then(|e| attribute(e.attributes, "full-path"));
    let path = root.ok_or_else(not_epub)?;
    let package = archive.text(&path)?.filter(|p| !p.is_empty()).ok_or_else(not_epub)?;
    Ok((path, package))
}

pub fn reading_order(archive: &mut Archive) -> Result<Vec<Option<String>>, LibraryError> {
    let (path, package) = package_of(archive)?;
    let Order { pages, closed, unlisted } = order_of(archive, &path, &package)?;
    let mut seen = HashSet::new();
    let pages = pages.into_iter().filter(|page| seen.insert(page.clone()));
    let pages = pages.map(|page| (!closed.contains(&page)).then_some(page));
    Ok(pages.chain(unlisted.then_some(None)).collect())
}

pub fn read_epub(bytes: &[u8]) -> Result<FileInfo, LibraryError> {
    let mut archive = Archive::open(bytes)?;
    let (path, package) = package_of(&mut archive)?;
    let metadata = re!(r"(?i)<(?:[\w-]+:)?metadata\b[\s\S]*?</(?:[\w-]+:)?metadata\s*>");
    let metadata = metadata.find(&package).map_or(package.as_str(), |m| m.as_str());

    let ids = elements(metadata, "identifier");
    let ids = ids
        .iter()
        .map(|e| identifier_from(&markup_text(e.content), &attribute(e.attributes, "scheme").unwrap_or_default()));
    Ok(FileInfo {
        identifiers: unique(ids),
        text: pages_text(&mut archive, &path, &package)?,
        title: first_text(metadata, "title"),
        authors: authors(metadata),
        date: date(metadata),
        publisher: first_text(metadata, "publisher"),
        language: first_text(metadata, "language"),
        description: first_text(metadata, "description"),
        book: true,
        ..FileInfo::default()
    })
}

fn authors(metadata: &str) -> Vec<String> {
    let mut roles = HashMap::new();
    for meta in elements(metadata, "meta") {
        if attribute(meta.attributes, "property").as_deref() == Some("role")
            && let Some(refined) = attribute(meta.attributes, "refines").filter(|id| !id.is_empty())
        {
            let id = refined.strip_prefix('#').unwrap_or(&refined).to_string();
            roles.insert(id, one_line(meta.content).unwrap_or_default());
        }
    }
    let wrote = |e: &Element| {
        let role = attribute(e.attributes, "role")
            .or_else(|| roles.get(&attribute(e.attributes, "id")?).cloned())
            .unwrap_or_default();
        !is_not_author(&role)
    };
    elements(metadata, "creator").iter().filter(|e| wrote(e)).filter_map(|e| one_line(e.content)).collect()
}

fn date(metadata: &str) -> Option<String> {
    let dates = elements(metadata, "date");
    let event = |e: &Element| attribute(e.attributes, "event").unwrap_or_default();
    let published = dates.iter().find(|e| re!("(?i)publication").is_match(&event(e)));
    let plain = || dates.iter().find(|e| event(e).is_empty());
    one_line(published.or_else(plain).or(dates.first())?.content)
}

struct Order {
    pages: Vec<String>,
    closed: HashSet<String>,
    unlisted: bool,
}

fn order_of(archive: &mut Archive, package_path: &str, package: &str) -> Result<Order, LibraryError> {
    let folder = package_path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut files = HashMap::new();
    for item in elements(package, "item") {
        let get = |name| attribute(item.attributes, name).filter(|v| !v.is_empty());
        let is_page = get("media-type").is_some_and(|kind| kind.to_ascii_lowercase().contains("html"));
        if let (Some(id), Some(href)) = (get("id"), get("href")) {
            files.insert(id, is_page.then(|| resolve(folder, &href)));
        }
    }
    let order = elements(package, "itemref");
    let order = order.iter().map(|e| files.get(&attribute(e.attributes, "idref").unwrap_or_default()));
    let order: Vec<Option<&Option<String>>> = order.collect();
    let encryption = archive.text("META-INF/encryption.xml")?.unwrap_or_default();
    let closed = elements(&encryption, "CipherReference")
        .iter()
        .map(|e| resolve("", &attribute(e.attributes, "URI").unwrap_or_default()))
        .collect();
    let unlisted = order.contains(&None);
    Ok(Order { pages: order.into_iter().flatten().flatten().cloned().collect(), closed, unlisted })
}

fn pages_text(archive: &mut Archive, package_path: &str, package: &str) -> Result<String, LibraryError> {
    let Order { pages: order, closed: mut left_out, .. } = order_of(archive, package_path, package)?;
    let last = &order[order.len().saturating_sub(LAST_PAGES)..];
    let mut text = String::new();
    let mut length = 0;
    for page in order.iter().take(FIRST_PAGES).chain(last) {
        if length > MAX_TEXT || !left_out.insert(page.to_string()) {
            continue;
        }
        if let Ok(Some(html)) = archive.text(page) {
            let page = markup_text(&html);
            length += page.chars().count() + 1;
            text.push_str(&page);
            text.push('\n');
        }
    }
    Ok(text)
}

pub fn resolve(folder: &str, href: &str) -> String {
    let path = href.split('#').next().unwrap_or_default();
    let path = decode_uri_component(path).unwrap_or_else(|| path.to_string());
    let mut out: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out.join("/")
}
