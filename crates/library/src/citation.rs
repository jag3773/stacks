//! A note's properties as a citation record, in CSL-JSON (what Pandoc, Quarto and Zotero read), and
//! what a record lacks for its type.

use logic::{front::PropertyValue, lang::tr};
use serde::{Deserialize, Serialize};

use crate::{
    js::{re, trim},
    metadata::dates::parse_date,
    names::{PersonName, names_from_property},
    properties::{PropertyKey, PropertyNames},
    text::{as_text, web_address},
};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct CslName {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub given: Option<String>,
    /// A name never split, such as an organization's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub literal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub non_dropping_particle: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
}

impl From<PersonName> for CslName {
    fn from(n: PersonName) -> Self {
        match n.literal {
            Some(literal) => CslName { literal: Some(literal), ..CslName::default() },
            None => CslName {
                family: n.family,
                given: n.given,
                literal: None,
                non_dropping_particle: n.particle,
                suffix: n.suffix,
            },
        }
    }
}

/// A date as CSL writes it: a year, with a month and a day when they are known.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct CslDate {
    pub date_parts: Vec<Vec<i32>>,
}

impl CslDate {
    /// The year, month and day that are known.
    pub fn parts(&self) -> &[i32] {
        self.date_parts.first().map_or(&[], Vec::as_slice)
    }
}

/// Declares the record once: its texts, its people and its dates, in the order the files keep.
macro_rules! csl_item {
    ($($(#[$rename:meta])? $field:ident: $type:ty,)*) => {
        /// A citation record. A field the note does not have is `None`, and is not written.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub struct CslItem {
            pub id: String,
            #[serde(rename = "type")]
            pub kind: String,
            $($(#[$rename])? #[serde(default, skip_serializing_if = "Option::is_none")] pub $field: Option<$type>,)*
        }
    };
}

csl_item! {
    title: String,
    author: Vec<CslName>,
    editor: Vec<CslName>,
    translator: Vec<CslName>,
    contributor: Vec<CslName>,
    issued: CslDate,
    accessed: CslDate,
    container_title: String,
    collection_title: String,
    publisher: String,
    publisher_place: String,
    volume: String,
    issue: String,
    page: String,
    edition: String,
    #[serde(rename = "ISBN")] isbn: String,
    #[serde(rename = "ISSN")] issn: String,
    #[serde(rename = "DOI")] doi: String,
    #[serde(rename = "URL")] url: String,
    language: String,
    #[serde(rename = "abstract")] summary: String,
}

/// The CSL type of a note's type, `None` for one Stacks does not know. "article" covers papers and news
/// alike: a volume, an issue, an ISSN or a DOI makes it a journal's.
pub(crate) fn csl_type(ours: &str, in_journal: bool) -> Option<&'static str> {
    Some(match ours {
        "book" => "book",
        "chapter" => "chapter",
        "article" if in_journal => "article-journal",
        "article" => "article-magazine",
        "paper" => "paper-conference",
        "report" => "report",
        "thesis" => "thesis",
        "reference" => "entry-encyclopedia",
        "webpage" => "webpage",
        "video" => "motion_picture",
        "audio" => "song",
        "software" => "software",
        "presentation" => "speech",
        "image" => "graphic",
        "document" => "document",
        _ => return None,
    })
}

/// A property as one text: the first of a list, and a link without its brackets and alias.
pub(crate) fn plain(v: &PropertyValue) -> String {
    match v {
        PropertyValue::List(items) => plain_text(items.first().map_or("", String::as_str)),
        other => plain_text(&as_text(other)),
    }
}

/// "[[Nature|the journal]]" is "Nature".
pub(crate) fn plain_text(s: &str) -> String {
    let link = re!(r"^\[\[([^\]|]*)(?:\|[^\]]*)?\]\]$").captures(s);
    trim(link.and_then(|m| m.get(1)).map_or(s, |target| target.as_str())).to_string()
}

/// The value of a property of a note.
pub(crate) fn property<'a>(properties: &'a [(String, PropertyValue)], name: &str) -> Option<&'a PropertyValue> {
    properties.iter().find(|(known, _)| known == name).map(|(_, value)| value)
}

/// An ISO date (YYYY, YYYY-MM or YYYY-MM-DD) as CSL writes it.
pub fn csl_date(iso: &str) -> Option<CslDate> {
    let date = parse_date(iso)?;
    let parts = date.split('-').map(|part| part.parse().ok()).collect::<Option<Vec<i32>>>()?;
    Some(CslDate { date_parts: vec![parts] })
}

/// The citation record of a note; `None` without a citekey. `names` tells which property holds each field.
pub fn note_to_csl(properties: &[(String, PropertyValue)], names: &PropertyNames) -> Option<CslItem> {
    use PropertyKey::*;
    let raw = |key| property(properties, names.get(key));
    let get = |key| raw(key).map(plain).filter(|s| !s.is_empty());
    let people = |key| {
        let list: Vec<CslName> = names_from_property(raw(key)?).into_iter().map(CslName::from).collect();
        (!list.is_empty()).then_some(list)
    };
    let in_journal = [Volume, Issue, Issn, Doi].into_iter().any(|key| get(key).is_some());
    Some(CslItem {
        id: get(Citekey)?,
        kind: csl_type(&get(Type).unwrap_or_default(), in_journal).unwrap_or("document").to_string(),
        title: get(Title),
        author: people(Authors),
        editor: people(Editors),
        translator: people(Translators),
        contributor: people(Contributors),
        // The full date, or the year when the note has only that.
        issued: get(Published).or_else(|| get(Year)).and_then(|date| csl_date(&date)),
        accessed: get(Accessed).and_then(|date| csl_date(&date)),
        container_title: get(Journal),
        collection_title: get(Series),
        publisher: get(Publisher),
        publisher_place: get(Place),
        volume: get(Volume),
        issue: get(Issue),
        page: get(Pages),
        edition: get(Edition),
        isbn: get(Isbn),
        issn: get(Issn),
        doi: get(Doi),
        url: raw(Url).and_then(web_address).map(String::from).or_else(|| get(Url)),
        language: get(Language),
        summary: get(Abstract),
    })
}

/// The fields a record needs beyond its key and title, by CSL type.
fn required(kind: &str) -> &'static [&'static str] {
    match kind {
        "book" => &["author or editor", "issued", "publisher"],
        "chapter" => &["author", "container-title", "issued", "publisher"],
        "article-journal" | "paper-conference" => &["author", "container-title", "issued"],
        "article-magazine" => &["container-title", "issued"],
        "thesis" => &["author", "publisher", "issued"],
        "report" => &["author or editor", "issued"],
        "webpage" | "software" => &["URL"],
        _ => &[],
    }
}

/// The fields a record lacks for its type, by their CSL names: `["issued", "publisher"]`. `field_label`
/// gives the name to show.
pub fn missing_fields(item: &CslItem) -> Vec<&'static str> {
    let has = |field: &str| match field {
        "author or editor" => item.author.is_some() || item.editor.is_some(),
        "author" => item.author.is_some(),
        "issued" => item.issued.is_some(),
        "publisher" => item.publisher.is_some(),
        "container-title" => item.container_title.is_some(),
        _ => item.url.is_some(),
    };
    let title = item.title.as_ref().is_none_or(String::is_empty).then_some("title");
    title.into_iter().chain(required(&item.kind).iter().copied().filter(|field| !has(field))).collect()
}

/// A field of `missing_fields` as it is shown.
pub fn field_label(field: &'static str) -> &'static str {
    match field {
        "title" => tr("title", "titre"),
        "author" => tr("author", "auteur"),
        "author or editor" => tr("author or editor", "auteur ou directeur de publication"),
        "issued" => tr("issued", "date de publication"),
        "publisher" => tr("publisher", "éditeur"),
        "container-title" => tr("container-title", "revue, livre ou site"),
        other => other,
    }
}

/// Several fields as they are shown: "issued, publisher".
pub(crate) fn field_labels(fields: &[&'static str]) -> String {
    fields.iter().map(|field| field_label(field)).collect::<Vec<_>>().join(", ")
}
