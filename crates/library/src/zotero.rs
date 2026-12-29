//! An export of Zotero by the Better BibTeX plugin ("Better BibTeX JSON") as records. Which note each item
//! goes to, and what is written there, is decided in `importers::plan` as for the other formats.

use std::collections::HashMap;

use logic::lang::tr;
use serde_json::{Map, Value};

use crate::{
    identifiers::normalize_doi,
    importers::{
        ImportError, Importer,
        detect::{Format, format_of},
        encoding::{decode, report_guess},
        json,
        record::{Diagnostic, Parsed, People, Record, Tag, fill, first_isbn, json_str, unique},
    },
    js::{re, trim},
    metadata::{
        dates::{parse_date, year_of},
        types::ReferenceData,
    },
    names::PersonName,
    text::json_text,
};

pub struct Zotero;

impl Importer for Zotero {
    fn name(&self) -> &'static str {
        "Zotero"
    }

    fn detects(&self, bytes: &[u8], file_name: &str) -> bool {
        format_of(bytes, file_name) == Some(Format::Zotero)
    }

    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError> {
        let (text, guessed) = decode(bytes);
        let mut parsed = parse_export(&text)?;
        report_guess(guessed, &mut parsed.diagnostics);
        Ok(parsed)
    }

    fn whole_library(&self) -> bool {
        true
    }
}

/// The library's type for a type of Zotero.
fn type_of(kind: &str) -> &'static str {
    match kind {
        "book" => "book",
        "bookSection" => "chapter",
        "journalArticle" | "magazineArticle" | "newspaperArticle" | "blogPost" => "article",
        "webpage" | "forumPost" => "webpage",
        "videoRecording" | "film" | "tvBroadcast" => "video",
        "audioRecording" | "podcast" | "radioBroadcast" => "audio",
        "report" => "report",
        "thesis" => "thesis",
        "presentation" => "presentation",
        "conferencePaper" | "preprint" => "paper",
        "computerProgram" => "software",
        "artwork" | "map" => "image",
        "encyclopediaArticle" | "dictionaryEntry" => "reference",
        _ => "document",
    }
}

/// The roles of those who made an item: its authors.
#[rustfmt::skip]
const PRIMARY: &[&str] = &[
    "author", "director", "presenter", "programmer", "podcaster", "artist", "performer", "creator", "interviewee",
    "sponsor", "inventor", "cartographer",
];
#[rustfmt::skip]
const CONTAINERS: &[&str] = &[
    "publicationTitle", "bookTitle", "proceedingsTitle", "websiteTitle", "blogTitle", "forumTitle",
    "encyclopediaTitle", "dictionaryTitle", "programTitle",
];
#[rustfmt::skip]
const PUBLISHERS: &[&str] = &[
    "publisher", "institution", "university", "company", "label", "studio", "distributor", "network", "repository",
];

/// The other fields the import reads, then those that are bookkeeping and not metadata.
#[rustfmt::skip]
const KNOWN: &[&str] = &[
    "title", "date", "dateAdded", "url", "accessDate", "abstractNote", "place", "volume", "issue", "pages", "edition",
    "series", "language", "ISBN", "ISSN", "DOI",
    "key", "version", "itemType", "citationKey", "creators", "tags", "relations", "dateModified", "uri", "itemID",
    "attachments", "notes", "autoJournalAbbreviation", "itemKey", "libraryID", "select", "collections", "citekey",
];

/// A creator as a name. One written in a single field stays whole; the particles that start a family name
/// are set apart.
pub fn zotero_name(creator: &Value) -> Option<PersonName> {
    let part = |key: &str| creator.get(key)?.as_str().map(trim).filter(|s| !s.is_empty()).map(String::from);
    let literal = |name: String| PersonName { literal: Some(name), ..PersonName::default() };
    if let Some(whole) = part("name") {
        return Some(literal(whole));
    }
    let (family, given) = match (part("lastName"), part("firstName")) {
        (Some(family), Some(given)) => (family, given),
        (family, given) => return family.or(given).map(literal),
    };
    let particles = re!(r"^((?:(?:van|von|de|der|den|del|della|di|da|du|dos|la|le|ten|ter|zu)\s+)+)(.+)$");
    let (particle, family) = match particles.captures(&family) {
        Some(m) => (Some(trim(&m[1]).to_string()), m[2].to_string()),
        None => (None, family),
    };
    Some(PersonName { given: Some(given), family: Some(family), particle, ..PersonName::default() })
}

/// The entries of a list of the item; none when it is absent or not a list.
fn list<'a>(item: &'a Map<String, Value>, key: &str) -> &'a [Value] {
    item.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default()
}

/// The metadata of an item. Without a title in Zotero there is none here, so that the title a note has is
/// never replaced by a key.
pub fn item_to_reference(item: &Map<String, Value>) -> ReferenceData {
    let text = |key: &str| json_str(item.get(key));
    let first = |keys: &[&str]| keys.iter().find_map(|key| text(key));
    let mut people = People::default();
    for creator in list(item, "creators") {
        let Some(name) = zotero_name(creator) else { continue };
        let role = match creator.get("creatorType").and_then(Value::as_str) {
            None => &mut people.authors,
            Some(role) if PRIMARY.contains(&role) => &mut people.authors,
            Some("editor") => &mut people.editors,
            Some("translator") => &mut people.translators,
            Some(_) => &mut people.contributors,
        };
        role.push(name);
    }
    let date = text("date").and_then(|date| parse_date(&date));
    // Zotero keeps the DOI of a type without that field in "Extra".
    let in_extra = || {
        let extra = json_text(item.get("extra")?);
        Some(re!(r"(?im)^DOI:\s*(\S+)").captures(&extra)?[1].to_string())
    };
    ReferenceData {
        kind: type_of(&text("itemType").unwrap_or_default()).to_string(),
        title: text("title").unwrap_or_default(),
        year: date.as_deref().and_then(year_of),
        date,
        publisher: first(PUBLISHERS),
        place: text("place"),
        journal: first(CONTAINERS),
        volume: text("volume"),
        issue: text("issue"),
        pages: text("pages"),
        edition: text("edition"),
        series: text("series"),
        language: text("language"),
        isbn: text("ISBN").as_deref().and_then(first_isbn),
        issn: text("ISSN"),
        doi: text("DOI").or_else(in_extra).as_deref().and_then(normalize_doi),
        url: text("url"),
        accessed: text("accessDate").and_then(|date| parse_date(&date)),
        abstract_text: text("abstractNote"),
        source: "Zotero".to_string(),
        ..people.into_data()
    }
}

/// The text of an entry of a list: a text itself, or the field that holds it.
fn entry_text(entry: &Value, field: &str) -> Option<String> {
    entry.as_str().or_else(|| entry.get(field)?.as_str()).filter(|s| !s.is_empty()).map(String::from)
}

/// An item as a record. `key` is its key in Zotero.
fn item_to_record(item: &Map<String, Value>, key: &str, kind: &str, collections: Vec<String>) -> Record {
    let citekey = item.get("citationKey").and_then(Value::as_str).filter(|key| !key.is_empty()).map(String::from);
    let is_known = |key: &str| [KNOWN, CONTAINERS, PUBLISHERS].iter().any(|list| list.contains(&key));
    let unmapped = item.iter().filter(|(key, v)| !is_known(key) && json_str(Some(v)).is_some());
    let tag = |tag: &Value| {
        let automatic = tag.get("type").and_then(Value::as_f64) == Some(1.);
        Some(Tag { tag: entry_text(tag, "tag")?, automatic })
    };
    Record {
        label: citekey.clone().unwrap_or_else(|| key.to_string()),
        citekey,
        zotero_key: Some(key.to_string()),
        zotero_library: None,
        source_type: kind.to_string(),
        data: item_to_reference(item),
        tags: list(item, "tags").iter().filter_map(tag).collect(),
        collections,
        attachments: list(item, "attachments").iter().filter_map(|a| entry_text(a, "path")).collect(),
        added: json_str(item.get("dateAdded")).and_then(|date| parse_date(&date)),
        notes: list(item, "notes").iter().filter_map(|note| entry_text(note, "note")).collect(),
        unmapped: unmapped.map(|(key, _)| key.clone()).collect(),
    }
}

/// The records of an export: its items, but not the attachments, notes and annotations among them. An item
/// without a key or a type is named and skipped.
///
/// A file cut short is refused, where another format would give the records it still holds: notes would
/// pass for deleted from Zotero.
pub fn parse_export(text: &str) -> Result<Parsed, ImportError> {
    let export = json::parse(text).map_err(|e| ImportError::Json(e.to_string()))?;
    let items = export.get("items").and_then(Value::as_array).ok_or(ImportError::NotZotero)?;
    let collections: Vec<&Value> =
        export.get("collections").and_then(Value::as_object).into_iter().flat_map(Map::values).collect();
    let name = |collection: &Value| entry_text(collection, "name");
    // The collections of each item, by its number.
    let mut of_item: HashMap<u64, Vec<String>> = HashMap::new();
    for collection in &collections {
        let Some(name) = name(collection) else { continue };
        let members = collection.get("items").and_then(Value::as_array).into_iter().flatten();
        for id in members.filter_map(Value::as_u64) {
            of_item.entry(id).or_default().push(name.clone());
        }
    }
    let mut parsed = Parsed { collections: unique(collections.iter().filter_map(|c| name(c))), ..Parsed::default() };
    let mut readable = items.is_empty();
    for (i, item) in items.iter().enumerate() {
        let field = |key: &str| item.get(key).and_then(Value::as_str).filter(|s| !s.is_empty());
        let (Some(fields), Some(key), Some(kind)) = (item.as_object(), field("key"), field("itemType")) else {
            let label = fill(tr("record {}", "référence {}"), &[&(i + 1).to_string()]);
            let problem = tr("no Zotero key or type; skipped", "pas de clé ou de type Zotero ; ignorée");
            parsed.diagnostics.push(Diagnostic::new(label, problem));
            continue;
        };
        readable = true;
        if matches!(kind, "attachment" | "note" | "annotation") {
            continue;
        }
        let collections = fields.get("itemID").and_then(Value::as_u64).and_then(|id| of_item.get(&id)).cloned();
        parsed.records.push(item_to_record(fields, key, kind, collections.unwrap_or_default()));
    }
    if readable { Ok(parsed) } else { Err(ImportError::NotZotero) }
}
