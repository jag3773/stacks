//! The metadata of any web page, from every layer that describes it.

mod tags;

use logic::lang::tr;
pub use tags::{MAX_PER_KEY, MAX_TAGS, read_meta};
use url::Url;

use super::{
    coins::coins_layer,
    dates::year_of,
    found::{Found, merge_found},
    html::{Page, start},
    http::{SourceError, decode_text, get, header, web_url},
    jsonld::read_json_ld,
    sites::site_layer,
    types::{ReferenceData, citekey_families},
};
use crate::{
    js::{re, trim},
    traits::Http,
};

/// "web page (schema.org, meta tags)": the layers that gave anything, for messages.
fn provenance(layers: &[(&Found, &str)]) -> String {
    let used: Vec<&str> = layers.iter().filter(|(l, _)| **l != Found::default()).map(|(_, name)| *name).collect();
    let page = tr("web page", "page web");
    if used.is_empty() { page.to_string() } else { format!("{page} ({})", used.join(", ")) }
}

pub fn parse_webpage(html: &str, url: &str) -> ReferenceData {
    let page = Page::parse(html);
    let ld = read_json_ld(&page);
    let meta = tags::layer(&page);
    let site = site_layer(&page, url, &ld);
    let title = [&site, &ld, &meta].into_iter().find_map(|l| l.title.as_deref());
    let coins = coins_layer(&page, title);
    // Most trusted first: what is known of the site, then schema.org, then COinS, then the tags, whose
    // journal may be only the name of the site.
    let found = merge_found(&[&site, &ld, &coins, &meta]);
    let source = provenance(&[
        (&site, tr("site reader", "lecteur du site")),
        (&ld, "schema.org"),
        (&meta, tr("meta tags", "balises meta")),
        (&coins, "COinS"),
    ]);
    let is_video = || {
        let host = Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default();
        re!(r"(?i)(^|\.)(youtube\.com|youtu\.be|vimeo\.com)$").is_match(&host)
    };
    let kind = found.kind.unwrap_or_else(|| if is_video() { "video" } else { "webpage" }.to_string());
    ReferenceData {
        title: found.title.unwrap_or_else(|| url.to_string()),
        family_names: citekey_families(&found.authors, &found.editors),
        authors: found.authors,
        editors: found.editors,
        translators: found.translators,
        contributors: found.contributors,
        names: found.names,
        year: found.date.as_deref().and_then(year_of),
        date: found.date,
        journal: found.journal.filter(|_| kind != "book"),
        publisher: found.publisher,
        isbn: found.isbn,
        doi: found.doi,
        pmid: found.pmid,
        // Never a `javascript:` or `data:` address a page gives for itself.
        url: Some(found.url.filter(|u| web_url(u).is_some()).unwrap_or_else(|| url.to_string())),
        abstract_text: found.abstract_text,
        language: found.language,
        volume: found.volume,
        issue: found.issue,
        pages: found.pages,
        edition: found.edition,
        place: found.place,
        issn: found.issn,
        source,
        kind,
        ..ReferenceData::default()
    }
}

/// A robot check or a sign-in wall in place of the page. Its title and tags describe the wall.
pub fn is_block_page(html: &str) -> bool {
    let title = re!(r"(?i)<title[^>]*>([^<]*)")
        .captures(start(html, 20_000))
        .map_or("", |m| m.get(1).map_or("", |t| t.as_str()));
    let wall = re!(concat!(
        r"(?i)^(Challenged|Just a moment|Attention Required|Access Denied|Robot Check|Are you a (human|robot)",
        r"|Security check|Pardon Our Interruption)\b"
    ));
    wall.is_match(trim(title))
        || re!(r"(?i)/errors/validateCaptcha|captcha-delivery\.com").is_match(start(html, 200_000))
}

pub async fn lookup_webpage(http: &dyn Http, url: &str) -> Result<Option<ReferenceData>, SourceError> {
    let Some(res) = get(http, url, "text/html,application/xhtml+xml").await? else { return Ok(None) };
    let html = decode_text(&res.body, header(&res, "content-type"));
    if is_block_page(&html) { Err(SourceError::Blocked) } else { Ok(Some(parse_webpage(&html, url))) }
}
