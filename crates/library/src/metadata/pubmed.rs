//! PubMed records, through the summaries of NCBI's E-utilities. They have no abstract; when a record names
//! a DOI, `lookup` asks Crossref for the rest.

use serde_json::Value;

use super::{
    dates::{parse_date, year_of},
    http::{SourceError, field, get_json, items, text},
    types::{ReferenceData, SplitNames, strip_tags},
};
use crate::{
    js::{re, trim},
    names::{PersonName, display_name, family_of},
    traits::Http,
};

pub fn pubmed_url(pmid: &str) -> String {
    format!("https://pubmed.ncbi.nlm.nih.gov/{pmid}/")
}

/// "Smith JA", a family name then initials. A group ("WHO Study Group") stays whole.
fn person(a: &Value) -> Option<PersonName> {
    let name = field(a, "name")?;
    let is_person = field(a, "authtype").is_none_or(|t| t.eq_ignore_ascii_case("author"));
    let parts = re!(r"^(.+?)\s+([A-Z]{1,4})(?:\s+(Jr|Sr|2nd|3rd|II|III|IV))?$").captures(name).filter(|_| is_person);
    let Some(m) = parts else { return Some(PersonName::literal(name)) };
    Some(PersonName {
        family: Some(m[1].to_string()),
        given: Some(m[2].chars().map(|c| format!("{c}.")).collect::<Vec<_>>().join(" ")),
        suffix: m.get(3).map(|s| s.as_str().to_string()),
        ..PersonName::default()
    })
}

/// PubMed writes "2020 Jan 15", "2020 Jan", "2020 Jan-Feb" or "2020 Spring".
pub fn pubmed_date(written: &str) -> Option<String> {
    let Some(m) = re!(r"^(\d{4})(?:\s+([A-Za-z]{3})[a-z]*(?:\s+(\d{1,2}))?)?").captures(trim(written)) else {
        return parse_date(written);
    };
    let part = |i| m.get(i).map_or("", |p| p.as_str());
    parse_date(&format!("{} {} {}", part(3), part(2), part(1))).or_else(|| parse_date(&m[1]))
}

/// A record of a summary; `None` when the number is unknown.
pub fn parse_pubmed(json: &Value, pmid: &str) -> Option<ReferenceData> {
    let rec = json.get("result")?.get(pmid)?;
    if field(rec, "error").is_some() {
        return None;
    }
    let one = |key| field(rec, key).map(String::from);
    // Titles end with a period, and a few hold markup.
    let title = strip_tags(field(rec, "title")?)?;
    let title = title.strip_suffix('.').unwrap_or(&title).to_string();
    let is_author = |a: &&Value| {
        field(a, "authtype")
            .is_none_or(|t| t.eq_ignore_ascii_case("author") || t.eq_ignore_ascii_case("collectivename"))
    };
    let authors: Vec<PersonName> = items(rec, "authors").iter().filter(is_author).filter_map(person).collect();
    let is_doi = |i: &&Value| field(i, "idtype").is_some_and(|t| t.eq_ignore_ascii_case("doi"));
    let doi = items(rec, "articleids").iter().rfind(is_doi).and_then(|i| field(i, "value"));
    let date = field(rec, "pubdate")
        .and_then(pubmed_date)
        .or_else(|| field(rec, "epubdate").and_then(pubmed_date))
        .or_else(|| field(rec, "sortpubdate").and_then(parse_date));
    let is_book_type = |t: &Value| text(t).is_some_and(|t| t.eq_ignore_ascii_case("book"));
    let is_book = field(rec, "booktitle").is_some() || items(rec, "pubtype").iter().any(is_book_type);
    Some(ReferenceData {
        kind: if is_book { "book" } else { "article" }.to_string(),
        title: Some(title).filter(|t| !t.is_empty())?,
        authors: authors.iter().map(display_name).collect(),
        family_names: authors.iter().map(family_of).collect(),
        names: SplitNames { authors: authors.into_iter().map(Some).collect(), ..SplitNames::default() },
        year: date.as_deref().and_then(year_of),
        date,
        journal: one("fulljournalname").or_else(|| one("source")).filter(|_| !is_book),
        volume: one("volume"),
        issue: one("issue"),
        pages: one("pages"),
        issn: one("issn").or_else(|| one("essn")),
        // In three letters: "eng".
        language: items(rec, "lang").iter().find_map(text).map(String::from),
        publisher: one("publishername"),
        place: one("publisherlocation"),
        doi: doi.and_then(|d| re!(r"^10\.\S+").find(d)).map(|d| d.as_str().to_string()),
        url: Some(pubmed_url(pmid)),
        source: "PubMed".to_string(),
        ..ReferenceData::default()
    })
}

pub async fn lookup_pubmed(http: &dyn Http, pmid: &str) -> Result<Option<ReferenceData>, SourceError> {
    if !re!(r"^\d{1,9}$").is_match(pmid) {
        return Ok(None);
    }
    let summary = "https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db=pubmed&retmode=json&id=";
    let json = get_json(http, &format!("{summary}{pmid}"), "application/json").await?;
    Ok(json.and_then(|json| parse_pubmed(&json, pmid)))
}
