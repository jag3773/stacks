use serde_json::Value;

use super::{
    dates::parse_date,
    http::{SourceError, encode_component, field, get_json, is_web, items, text},
    types::{ReferenceData, SplitNames, join_title, strip_tags, year_from},
};
use crate::{
    js::{re, trim},
    names::{PersonName, display_name, family_of},
    text::json_text,
    traits::Http,
};

fn kind_of(csl: &str) -> &'static str {
    match csl {
        "book" | "monograph" | "edited-book" | "reference-book" => "book",
        "book-chapter" | "chapter" | "book-section" => "chapter",
        "proceedings-article" | "paper-conference" | "posted-content" => "paper",
        "report" => "report",
        "dissertation" | "thesis" => "thesis",
        "dataset" => "document",
        "reference-entry" | "entry-encyclopedia" => "reference",
        _ => "article",
    }
}

fn first<'a>(work: &'a Value, key: &str) -> Option<&'a Value> {
    match work.get(key)? {
        Value::Array(items) => items.first(),
        one => Some(one),
    }
}

fn written(v: Option<&Value>) -> Option<String> {
    let v = v.filter(|v| v.is_string() || v.is_number())?;
    Some(trim(&json_text(v)).to_string()).filter(|s| !s.is_empty())
}

fn identifier(work: &Value, key: &str) -> Option<String> {
    let s = text(first(work, key)?)?;
    re!(r"[\s,;]+").split(s).next().map(String::from)
}

fn person(p: &Value) -> Option<PersonName> {
    let part = |key| field(p, key).map(String::from);
    let family = part("family");
    if family.is_none() {
        return part("literal").or_else(|| part("name")).map(|name| PersonName::literal(&name));
    }
    Some(PersonName {
        given: part("given"),
        family,
        particle: part("non-dropping-particle").or_else(|| part("dropping-particle")),
        suffix: part("suffix"),
        literal: None,
    })
}

pub fn parse_csl(work: &Value, doi: &str, source: &str) -> Option<ReferenceData> {
    let title = text(first(work, "title")?)?;
    let [authors, editors, translators] =
        ["author", "editor", "translator"].map(|key| items(work, key).iter().filter_map(person).collect::<Vec<_>>());
    let date_of = |key| work.get(key)?.get("date-parts")?.get(0)?.as_array();
    let date = date_of("issued").or_else(|| date_of("published")).map_or(&[][..], Vec::as_slice);
    let kind = kind_of(field(work, "type").unwrap_or_default());
    let shown = |people: &[PersonName]| people.iter().map(display_name).collect();
    let leading = if authors.is_empty() { &editors } else { &authors };
    Some(ReferenceData {
        kind: kind.to_string(),
        title: join_title(title, first(work, "subtitle").and_then(text).unwrap_or_default()),
        authors: shown(&authors),
        family_names: leading.iter().map(family_of).collect(),
        editors: shown(&editors),
        translators: shown(&translators),
        date: parse_date(&date.iter().take(3).map(json_text).collect::<Vec<_>>().join("-")),
        year: date.first().and_then(|year| year_from(&json_text(year))),
        journal: written(first(work, "container-title")).filter(|_| kind != "book"),
        volume: written(work.get("volume")),
        issue: written(work.get("issue")),
        pages: written(work.get("page")),
        edition: written(work.get("edition")),
        place: written(work.get("publisher-place")),
        series: written(first(work, "collection-title")),
        language: written(work.get("language")),
        issn: identifier(work, "ISSN"),
        publisher: written(work.get("publisher")),
        abstract_text: field(work, "abstract").and_then(strip_tags),
        isbn: identifier(work, "ISBN").map(|isbn| isbn.replace('-', "")),
        doi: Some(field(work, "DOI").unwrap_or(doi).to_string()),
        url: field(work, "URL").filter(|url| is_web(url)).map(String::from),
        names: SplitNames {
            authors: authors.into_iter().map(Some).collect(),
            editors: editors.into_iter().map(Some).collect(),
            translators: translators.into_iter().map(Some).collect(),
            contributors: Vec::new(),
        },
        source: source.to_string(),
        ..ReferenceData::default()
    })
}

pub async fn lookup_crossref(
    http: &dyn Http,
    doi: &str,
    mailto: Option<&str>,
) -> Result<Option<ReferenceData>, SourceError> {
    let query =
        mailto.filter(|m| !m.is_empty()).map_or_else(String::new, |m| format!("?mailto={}", encode_component(m)));
    let url = format!("https://api.crossref.org/works/{}{query}", encode_component(doi));
    let json = get_json(http, &url, "application/json").await?;
    Ok(json.and_then(|json| parse_csl(json.get("message")?, doi, "Crossref")))
}

pub async fn lookup_doi_org(http: &dyn Http, doi: &str) -> Result<Option<ReferenceData>, SourceError> {
    let url = format!("https://doi.org/{}", encode_component(doi));
    let json = get_json(http, &url, "application/vnd.citationstyles.csl+json").await?;
    Ok(json.and_then(|json| parse_csl(&json, doi, "doi.org")))
}
