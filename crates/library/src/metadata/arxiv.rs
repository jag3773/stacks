//! Papers from arXiv, whose service answers in Atom.

use super::{
    dates::parse_date,
    http::{SourceError, decode_text, encode_component, get, header},
    types::{ReferenceData, strip_tags, year_from},
};
use crate::{citekey::family_from_full_name, js::re, traits::Http};

/// What the first element of this name holds, as it is written.
fn raw_tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let start = xml.find(&format!("<{name}"))?;
    let inside = start + xml[start..].find('>')? + 1;
    let length = xml[inside..].find(&format!("</{name}>"))?;
    Some(&xml[inside..inside + length])
}

fn tag(xml: &str, name: &str) -> Option<String> {
    strip_tags(raw_tag(xml, name)?)
}

pub fn parse_arxiv(xml: &str, id: &str) -> Option<ReferenceData> {
    let entry = raw_tag(xml, "entry")?;
    // An unknown number gives an entry with this title.
    let title = tag(entry, "title").filter(|t| !t.eq_ignore_ascii_case("error"))?;
    let author = re!(r"<author>\s*<name>((?s:.*?))</name>");
    let authors: Vec<String> = author.captures_iter(entry).filter_map(|m| strip_tags(&m[1])).collect();
    let published = tag(entry, "published").unwrap_or_default();
    Some(ReferenceData {
        kind: "paper".to_string(),
        title,
        family_names: authors.iter().map(|a| family_from_full_name(a)).collect(),
        authors,
        date: parse_date(&published),
        year: year_from(&published),
        journal: tag(entry, "arxiv:journal_ref").or_else(|| Some("arXiv".to_string())),
        abstract_text: tag(entry, "summary"),
        doi: tag(entry, "arxiv:doi"),
        url: Some(format!("https://arxiv.org/abs/{id}")),
        source: "arXiv".to_string(),
        ..ReferenceData::default()
    })
}

pub async fn lookup_arxiv(http: &dyn Http, id: &str) -> Result<Option<ReferenceData>, SourceError> {
    // Old numbers such as hep-th/9901001 keep their slash.
    let query = encode_component(id).replace("%2F", "/");
    let url = format!("https://export.arxiv.org/api/query?id_list={query}");
    let Some(res) = get(http, &url, "application/atom+xml").await? else { return Ok(None) };
    let xml = decode_text(&res.body, header(&res, "content-type"));
    let found = parse_arxiv(&xml, id);
    if found.is_none() && !xml.contains("</feed>") { Err(SourceError::Malformed) } else { Ok(found) }
}
