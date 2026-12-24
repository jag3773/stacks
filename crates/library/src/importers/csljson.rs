//! CSL-JSON, the format Pandoc, Quarto, Zotero and Better BibTeX write: the reverse of `citation`.

mod values;

use std::collections::HashSet;

use logic::lang::tr;
use serde_json::{Map, Value};

pub use values::{csl_date_to_iso, csl_name};

use super::{
    ImportError, Importer,
    encoding::{decode, report_guess},
    json,
    record::{Diagnostic, Parsed, People, Record, fill, first_isbn, json_str, split_keywords, tags},
};
use crate::{
    identifiers::normalize_doi,
    js::{is_space, re},
    metadata::{dates::year_of, types::ReferenceData},
    names::PersonName,
};

pub struct CslJson;

impl Importer for CslJson {
    fn name(&self) -> &'static str {
        "CSL-JSON"
    }

    fn detects(&self, bytes: &[u8], file_name: &str) -> bool {
        super::detect::format_of(bytes, file_name) == Some(super::detect::Format::CslJson)
    }

    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError> {
        let (text, guessed) = decode(bytes);
        let mut parsed = parse_csl_json(&text)?;
        report_guess(guessed, &mut parsed.diagnostics);
        Ok(parsed)
    }
}

/// The library's type for a type of CSL.
fn type_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "article" | "article-journal" | "article-magazine" | "article-newspaper" | "post-weblog" | "periodical" => {
            "article"
        }
        "book" | "classic" | "collection" => "book",
        "chapter" => "chapter",
        "paper-conference" => "paper",
        "report" => "report",
        "thesis" => "thesis",
        "webpage" | "post" => "webpage",
        "motion_picture" | "broadcast" => "video",
        "song" => "audio",
        "software" => "software",
        "speech" => "presentation",
        "graphic" | "map" | "figure" => "image",
        "entry-encyclopedia" | "entry-dictionary" | "entry" => "reference",
        "document"
        | "manuscript"
        | "personal_communication"
        | "interview"
        | "dataset"
        | "standard"
        | "patent"
        | "legal_case"
        | "legislation"
        | "bill"
        | "pamphlet"
        | "review"
        | "review-book"
        | "event"
        | "performance"
        | "musical_score"
        | "regulation"
        | "treaty"
        | "hearing" => "document",
        _ => return None,
    })
}

/// The roles of those who made a work: the first that has names gives its authors.
const PRIMARY: &[&str] = &["author", "director", "composer", "performer", "interviewer", "creator"];
#[rustfmt::skip]
const OTHER_PEOPLE: &[&str] = &[
    "illustrator", "narrator", "compiler", "contributor", "editorial-director", "curator", "host", "organizer",
    "producer", "recipient", "guest",
];

/// Fields the import reads beside the people, then those that are bookkeeping and not metadata.
#[rustfmt::skip]
const KNOWN: &[&str] = &[
    "id", "citation-key", "type", "title", "issued", "accessed", "container-title", "collection-title", "publisher",
    "publisher-place", "volume", "issue", "page", "edition", "ISBN", "ISSN", "DOI", "URL", "language", "abstract",
    "keyword", "note", "editor", "translator", "collection-editor",
    "source", "journalAbbreviation", "shortTitle", "number-of-pages", "page-first", "system_id", "_graph", "custom",
];

/// The names of a role, and a word on those that cannot be read.
fn people(item: &Map<String, Value>, role: &str, problem: &mut impl FnMut(&str, &[&str])) -> Vec<PersonName> {
    let Some(value) = item.get(role) else { return Vec::new() };
    let Some(list) = value.as_array() else {
        problem(tr("{} isn't a list of names", "{} n'est pas une liste de noms"), &[role]);
        return Vec::new();
    };
    let names: Vec<PersonName> = list.iter().filter_map(csl_name).collect();
    let unread = list.len() - names.len();
    if unread > 0 {
        let what = if unread == 1 {
            tr("{} unreadable name in {}", "{} nom illisible dans {}")
        } else {
            tr("{} unreadable names in {}", "{} noms illisibles dans {}")
        };
        problem(what, &[&unread.to_string(), role]);
    }
    names
}

/// The people of an item. Those who made a film are its directors, not its authors.
fn roles(item: &Map<String, Value>, is_book: bool, problem: &mut impl FnMut(&str, &[&str])) -> People {
    let mut out = People::default();
    let mut primary = PRIMARY.iter();
    for role in primary.by_ref() {
        out.authors = people(item, role, problem);
        if !out.authors.is_empty() {
            break;
        }
    }
    out.editors = people(item, "editor", problem);
    if is_book {
        out.editors.extend(people(item, "collection-editor", problem));
    }
    out.translators = people(item, "translator", problem);
    for role in primary.chain(OTHER_PEOPLE) {
        out.contributors.extend(people(item, role, problem));
    }
    out
}

/// An item as a record. `index`, from 1, names one without an id.
pub fn csl_item_to_record(item: &Map<String, Value>, index: usize, diagnostics: &mut Vec<Diagnostic>) -> Record {
    let text = |key: &str| json_str(item.get(key));
    let id = text("citation-key").or_else(|| text("id"));
    // Zotero writes the address of the item, whose keys belong to the user's library or to a group's.
    let address = re!(r"^https?://zotero\.org/(?:users/\w+|groups/(\d+))/items/([A-Z0-9]{8})$");
    let zotero = id.as_deref().and_then(|id| address.captures(id));
    // Such an address, or a number alone, is not a citekey.
    let is_key = |id: &String| !id.bytes().all(|b| b.is_ascii_digit()) && !id.contains(is_space);
    let citekey = id.clone().filter(|id| zotero.is_none() && is_key(id));
    let label = citekey.clone().unwrap_or_else(|| fill(tr("record {}", "référence {}"), &[&index.to_string()]));
    let mut problem = |what: &str, values: &[&str]| diagnostics.push(Diagnostic::new(&label, fill(what, values)));
    match (&id, &citekey) {
        (None, _) => problem(
            tr(
                "no id; a citekey is made from the pattern in settings",
                "pas d'id ; la clé de citation est formée d'après le modèle des réglages",
            ),
            &[],
        ),
        (Some(id), None) => problem(
            tr(
                "id \"{}\" isn't a citekey; one is made from the pattern in settings",
                "l'id « {} » n'est pas une clé de citation ; elle est formée d'après le modèle des réglages",
            ),
            &[id],
        ),
        _ => {}
    }
    let csl_type = text("type").unwrap_or_default();
    let kind = type_of(&csl_type).unwrap_or_else(|| {
        match csl_type.as_str() {
            "" => problem(tr("no type; imported as a document", "pas de type ; importé comme un document"), &[]),
            _ => problem(
                tr("type \"{}\" imported as a document", "type « {} » inconnu, importé comme un document"),
                &[&csl_type],
            ),
        }
        "document"
    });
    let people = roles(item, kind == "book", &mut problem);
    let title = text("title").unwrap_or_default();
    if title.is_empty() {
        problem(tr("no title", "pas de titre"), &[]);
    }
    let date = item.get("issued").and_then(csl_date_to_iso);
    if item.contains_key("issued") && date.is_none() {
        problem(tr("issued date can't be read", "date de publication illisible"), &[]);
    }
    let data = ReferenceData {
        kind: kind.to_string(),
        title,
        year: date.as_deref().and_then(year_of),
        date,
        publisher: text("publisher"),
        place: text("publisher-place"),
        journal: text("container-title"),
        volume: text("volume"),
        issue: text("issue"),
        pages: text("page"),
        edition: text("edition"),
        series: text("collection-title"),
        language: text("language"),
        isbn: text("ISBN").as_deref().and_then(first_isbn),
        issn: text("ISSN"),
        doi: text("DOI").as_deref().and_then(normalize_doi),
        url: text("URL"),
        accessed: item.get("accessed").and_then(csl_date_to_iso),
        abstract_text: text("abstract"),
        source: "CSL-JSON".to_string(),
        ..people.into_data()
    };
    let keywords = match item.get("keyword") {
        Some(Value::Array(list)) => list.iter().filter_map(|k| json_str(Some(k))).collect(),
        keyword => json_str(keyword).map(|list| split_keywords(&list)).unwrap_or_default(),
    };
    let is_known = |key: &str| [KNOWN, PRIMARY, OTHER_PEOPLE].iter().any(|list| list.contains(&key));
    let holds = |v: &Value| v.is_array() || v.is_object() || json_str(Some(v)).is_some();
    Record {
        label,
        citekey,
        zotero_key: zotero.as_ref().map(|address| address[2].to_string()),
        zotero_library: zotero.as_ref().and_then(|address| address.get(1)).map(|g| format!("groups/{}", g.as_str())),
        source_type: if csl_type.is_empty() { "(none)".to_string() } else { csl_type },
        data,
        tags: tags(keywords),
        notes: text("note").into_iter().collect(),
        unmapped: item.iter().filter(|(key, v)| !is_known(key) && holds(v)).map(|(key, _)| key.clone()).collect(),
        ..Record::default()
    }
}

/// The records of a CSL-JSON text: a list of items, one item, or `{"items": [...]}`. What is not an item,
/// and an item whose id an earlier one has, are named and skipped. So are the broken items of a list whose
/// others can be read.
pub fn parse_csl_json(text: &str) -> Result<Parsed, ImportError> {
    let (items, mut diagnostics) = match json::parse(text) {
        Ok(Value::Array(items)) => (items, Vec::new()),
        Ok(Value::Object(mut item)) => match item.get_mut("items").and_then(Value::as_array_mut) {
            Some(items) if items.is_empty() => return Err(ImportError::NotCslJson),
            Some(items) => (std::mem::take(items), Vec::new()),
            None => (vec![Value::Object(item)], Vec::new()),
        },
        Ok(_) => return Err(ImportError::NotCslJson),
        Err(e) => json::salvage(text).ok_or(ImportError::Json(e.to_string()))?,
    };
    let mut records = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (i, item) in items.iter().enumerate() {
        let index = (i + 1).to_string();
        let Some(item) = item.as_object() else {
            let label = fill(tr("record {}", "référence {}"), &[&index]);
            diagnostics.push(Diagnostic::new(label, tr("not an object; skipped", "n'est pas un objet ; ignorée")));
            continue;
        };
        let record = csl_item_to_record(item, i + 1, &mut diagnostics);
        if record.citekey.as_ref().is_some_and(|key| !seen.insert(key.to_lowercase())) {
            let problem = tr(
                "id used by an earlier record; record {} skipped",
                "id déjà pris par une référence précédente ; la référence {} est ignorée",
            );
            diagnostics.push(Diagnostic::new(record.label, fill(problem, &[&index])));
            continue;
        }
        records.push(record);
    }
    Ok(Parsed { records, diagnostics, collections: Vec::new() })
}
