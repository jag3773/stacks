//! Readers for the sites whose useful data is not in standard tags, after the matching Zotero
//! translators. Each gives only what it finds; the general layers give the rest.

mod amazon;
mod goodreads;

use scraper::ElementRef;
use url::Url;

use super::{
    dates::parse_date,
    found::Found,
    html::{Page, block_text, element_text, sel},
};
use crate::js::{re, trim};

/// The layer of the site a page is from, nothing for any other site.
pub fn site_layer(page: &Page, url: &str, ld: &Found) -> Found {
    let Ok(url) = Url::parse(url) else { return Found::default() };
    let host = url.host_str().unwrap_or_default();
    let amazon = re!(r"(^|\.)amazon\.(com|ca|co\.uk|com\.au|de|fr|it|es|nl|in|co\.jp|com\.br|com\.mx|se|pl|sg)$");
    let is_or_under = |site: &str| host.strip_suffix(site).is_some_and(|sub| sub.is_empty() || sub.ends_with('.'));
    if amazon.is_match(host) {
        amazon::read(page)
    } else if is_or_under("goodreads.com") {
        goodreads::read(page)
    } else if is_or_under("kobo.com") {
        kobo(page, ld)
    } else if host == "github.com" {
        github(page, url.as_str())
    } else {
        Found::default()
    }
}

/// The description of a book, as paragraphs.
fn description(element: Option<ElementRef>) -> Option<String> {
    block_text(element?)
}

/// Kobo puts an advertisement before the descriptions of its JSON-LD.
fn kobo(page: &Page, ld: &Found) -> Found {
    let blurb = re!(r#"^Read "[\s\S]*?" by [\s\S]*? available from Rakuten Kobo\.\s*"#);
    let from_ld = || ld.abstract_text.as_ref().map(|a| blurb.replace(a, "").to_string()).filter(|a| !a.is_empty());
    let mut details = page.all(sel!(".bookitem-secondary-metadata li")).map(element_text);
    let release = details.find(|text| re!("(?i)release date").is_match(text));
    Found {
        abstract_text: description(page.first(sel!(".synopsis-description"))).or_else(from_ld),
        date: release.and_then(|text| parse_date(&text)),
        ..Found::default()
    }
}

/// The first parts of GitHub's own addresses, which are no one's account.
const RESERVED: &str = "about apps collections contact customer-stories enterprise events explore features issues login \
    marketplace new notifications orgs organizations pricing pulls readme search security settings site sponsors team \
    topics trending users";

/// The owner and the name of the repository a GitHub address shows, at its root or in a folder or file.
pub fn github_repo(url: &str) -> Option<(String, String)> {
    let url = Url::parse(url).ok().filter(|u| u.host_str() == Some("github.com"))?;
    let mut parts = url.path().split('/').filter(|part| !part.is_empty());
    let (owner, repo) = (parts.next()?, parts.next()?);
    let reserved = RESERVED.split_ascii_whitespace().any(|name| owner.eq_ignore_ascii_case(name));
    let other_view = parts.next().is_some_and(|view| view != "tree" && view != "blob");
    let valid = re!("^[A-Za-z0-9-]+$").is_match(owner) && re!(r"^[\w.-]+$").is_match(repo);
    (valid && !reserved && !other_view)
        .then(|| (owner.to_string(), repo.strip_suffix(".git").unwrap_or(repo).to_string()))
}

fn github(page: &Page, url: &str) -> Found {
    let Some((owner, repo)) = github_repo(url) else { return Found::default() };
    let written = page.first(sel!(r#"meta[property="og:description"]"#)).and_then(|el| el.attr("content"));
    // GitHub adds a period and an invitation to sign up after the repository's description.
    let tail = format!(" Contribute to {owner}/{repo} development by creating an account on GitHub.");
    let about = written.map(|text| match text.strip_suffix(&tail) {
        Some(own) => trim(own.strip_suffix('.').unwrap_or(own)),
        None => trim(text),
    });
    Found {
        kind: Some("software".to_string()),
        title: Some(repo),
        authors: vec![owner],
        journal: Some("GitHub".to_string()),
        abstract_text: about.filter(|a| !a.is_empty() && !a.starts_with("Contribute to ")).map(String::from),
        ..Found::default()
    }
}
