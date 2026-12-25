//! RIS files, as EndNote, Mendeley, Zotero and databases write them.
//!
//! A record goes from "TY  - " to "ER  - ". Each line is a tag of two characters, two spaces, a hyphen
//! and the value; tags such as AU, KW and L1 repeat. Programs differ on the spaces, so one is accepted.

mod lines;

use std::collections::HashSet;

use logic::lang::tr;

pub use lines::{RisRecord, parse_ris_records};

use super::{
    ImportError, Importer,
    encoding::{decode, report_guess},
    record::{Diagnostic, Parsed, People, Record, fill, filled, tags},
};
use crate::{
    identifiers::{canonical_isbn, normalize_doi},
    js::{is_space, re},
    metadata::{
        dates::{parse_date, year_of},
        types::ReferenceData,
    },
    names::{PersonName, display_name, parse_name},
};

pub struct Ris;

impl Importer for Ris {
    fn name(&self) -> &'static str {
        "RIS"
    }

    fn detects(&self, bytes: &[u8], file_name: &str) -> bool {
        super::detect::format_of(bytes, file_name) == Some(super::detect::Format::Ris)
    }

    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError> {
        let (text, guessed) = decode(bytes);
        let mut parsed = parse_ris(&text);
        report_guess(guessed, &mut parsed.diagnostics);
        Ok(parsed)
    }
}

/// The library's type for a type of RIS.
fn type_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "JOUR" | "JFULL" | "EJOUR" | "MGZN" | "NEWS" | "BLOG" | "INPR" | "ABST" => "article",
        "BOOK" | "EBOOK" | "EDBOOK" | "CLSWK" | "SER" => "book",
        "CHAP" | "ECHAP" => "chapter",
        "CONF" | "CPAPER" => "paper",
        "RPRT" | "GOVDOC" => "report",
        "THES" => "thesis",
        "ELEC" | "WEB" => "webpage",
        "COMP" => "software",
        "VIDEO" | "MPCT" | "ADVS" => "video",
        "SOUND" | "MUSIC" => "audio",
        "ENCYC" | "DICT" => "reference",
        "ART" | "MAP" | "FIGURE" => "image",
        "SLIDE" => "presentation",
        "GEN" | "MANSCPT" | "UNPB" | "PCOMM" | "ICOMM" | "CASE" | "STAT" | "BILL" | "PAT" | "STAND" | "DATA"
        | "PAMP" | "CTLG" | "HEAR" | "LEGAL" | "AGGR" | "ANCIENT" => "document",
        _ => return None,
    })
}

/// Tags the import reads, then those that are bookkeeping and not metadata.
#[rustfmt::skip]
const KNOWN: &[&str] = &[
    "TY", "ER", "ID", "TI", "T1", "CT", "BT", "T2", "JO", "JF", "JA", "J1", "J2", "T3", "AU", "A1", "A2", "ED", "A3",
    "A4", "PY", "Y1", "DA", "Y2", "PB", "CY", "PP", "VL", "IS", "SP", "EP", "ET", "SN", "DO", "UR", "L1", "L2", "L4",
    "LA", "AB", "N2", "KW", "N1",
    "DB", "DP", "AN", "C1", "ST",
];

/// A date of RIS as ISO: "2021/05/04/", "2021///", "2021-05-04", "2021/05/04/Spring".
pub fn ris_date(written: &str) -> Option<String> {
    let Some(m) = re!(r"^(\d{4})(?:[/-](\d{1,2})?(?:[/-](\d{1,2})?)?)?").captures(written) else {
        return parse_date(written);
    };
    match (m.get(2), m.get(3)) {
        (Some(month), Some(day)) => parse_date(&format!("{}-{:0>2}-{:0>2}", &m[1], month.as_str(), day.as_str())),
        (Some(month), None) => parse_date(&format!("{}-{:0>2}", &m[1], month.as_str())),
        _ => parse_date(&m[1]),
    }
}

/// "Last, First" or "Last, First, Suffix"; "First Last" and organizations as `parse_name` reads them.
fn ris_name(written: &str) -> Option<PersonName> {
    Some(parse_name(written)).filter(|name| !display_name(name).is_empty())
}

/// What an SN tag holds: the first ISBN and the first ISSN, and each value that is neither.
fn serial_numbers(record: &RisRecord) -> (Option<String>, Option<String>, Vec<String>) {
    let (mut isbn, mut issn, mut neither) = (None, None, Vec::new());
    for value in record.all(&["SN"]) {
        let mut known = false;
        for part in re!(r"[\s,;]+").split(value) {
            if let Some(found) = canonical_isbn(part) {
                isbn.get_or_insert(found);
            } else if re!(r"^\d{4}-?\d{3}[\dXx]$").is_match(part) {
                issn.get_or_insert(part.to_uppercase());
            } else {
                continue;
            }
            known = true;
        }
        if !known {
            neither.push(value.to_string());
        }
    }
    (isbn, issn, neither)
}

/// A record of the file, `index` from 1, as a record of the library.
pub fn ris_to_record(ris: &RisRecord, index: usize, diagnostics: &mut Vec<Diagnostic>) -> Record {
    let one = |tags: &[&str]| ris.one(tags);
    let id = one(&["ID"]);
    // A number alone is the record's place in a database, not a citekey.
    let is_key = |id: &String| !id.bytes().all(|b| b.is_ascii_digit()) && !id.contains(is_space);
    let citekey = id.clone().filter(is_key);
    let label = citekey.clone().unwrap_or_else(|| {
        fill(tr("record {} (line {})", "référence {} (ligne {})"), &[&index.to_string(), &ris.line.to_string()])
    });
    let mut problem = |what: &str, values: &[&str]| diagnostics.push(Diagnostic::new(&label, fill(what, values)));
    if let (Some(id), None) = (&id, &citekey) {
        let what = tr(
            "ID \"{}\" isn't a citekey; one is made from the pattern in settings",
            "l'ID « {} » n'est pas une clé de citation ; elle est formée d'après le modèle des réglages",
        );
        problem(what, &[id]);
    }
    let ris_type = one(&["TY"]).unwrap_or_default().to_uppercase();
    let kind = type_of(&ris_type).unwrap_or_else(|| {
        match ris_type.as_str() {
            "" => problem(tr("no type; imported as a document", "pas de type ; importé comme un document"), &[]),
            _ => problem(
                tr("type {} imported as a document", "type {} inconnu, importé comme un document"),
                &[&ris_type],
            ),
        }
        "document"
    });
    let names = |tags: &[&str]| ris.all(tags).into_iter().filter_map(ris_name).collect::<Vec<_>>();
    let title = one(&["TI", "T1", "CT"]).or_else(|| one(&["BT"]).filter(|_| kind == "book")).unwrap_or_default();
    if title.is_empty() {
        problem(tr("no title", "pas de titre"), &[]);
    }

    // DA is the whole date where a program, as Zotero does, puts only the year in PY.
    let whole = one(&["DA"]).and_then(|date| ris_date(&date));
    let year = one(&["PY", "Y1"]).and_then(|date| ris_date(&date));
    let date = match (whole, year) {
        (Some(whole), Some(year)) if whole.get(..4) != year.get(..4) || whole.len() < year.len() => Some(year),
        (whole, year) => whole.or(year),
    };
    if let (Some(written), None) = (one(&["PY", "Y1", "DA"]), &date) {
        problem(tr("date \"{}\" can't be read", "date illisible : « {} »"), &[&written]);
    }
    let (isbn, issn, unread) = serial_numbers(ris);
    let written_doi = one(&["DO"]);
    let doi = written_doi.as_deref().and_then(normalize_doi);
    if let (Some(written), None) = (&written_doi, &doi) {
        problem(tr("DO \"{}\" isn't a DOI", "DO « {} » n'est pas un DOI"), &[written]);
    }
    for value in &unread {
        problem(tr("SN \"{}\" isn't an ISBN or ISSN", "SN « {} » n'est ni un ISBN ni un ISSN"), &[value]);
    }

    let journal = match kind {
        "book" if one(&["T2", "JF", "JO"]).is_none() => None,
        _ => one(&["T2", "JF", "JO", "BT", "J1", "JA", "J2"]),
    };
    let is_web = |url: &&&str| re!(r"(?i)^https?://").is_match(url);
    let urls = ris.all(&["UR"]);
    let pages = match (one(&["SP"]), one(&["EP"])) {
        (Some(first), Some(last)) if first != last => Some(format!("{first}-{last}")),
        (first, _) => first,
    };
    // A2 is the editor of a book or a chapter, and for an article the one of the journal.
    let people = People {
        authors: names(&["AU", "A1"]),
        editors: names(&["A2", "ED"]),
        translators: names(&["A4"]),
        contributors: names(&["A3"]),
    };
    let data = ReferenceData {
        kind: kind.to_string(),
        title,
        year: date.as_deref().and_then(year_of),
        date,
        publisher: one(&["PB"]),
        place: one(&["CY", "PP"]),
        journal,
        volume: one(&["VL"]),
        issue: one(&["IS"]),
        pages,
        edition: one(&["ET"]),
        series: one(&["T3"]),
        language: one(&["LA"]),
        isbn,
        issn,
        doi,
        url: urls.iter().find(is_web).or(urls.first()).map(|url| url.to_string()),
        accessed: one(&["Y2"]).and_then(|date| ris_date(&date)),
        abstract_text: one(&["AB", "N2"]),
        source: "RIS".to_string(),
        ..people.into_data()
    };
    let texts = |tags: &[&str]| ris.all(tags).into_iter().map(String::from).collect::<Vec<_>>();
    // L1 is a file and L4 a picture. L2 leads to the full text: an address, unless it names a file.
    let mut attachments = texts(&["L1", "L4"]);
    attachments.extend(texts(&["L2"]).into_iter().filter(|link| !re!("(?i)^https?:").is_match(link)));
    let is_unknown = |tag: &&String| !KNOWN.contains(&tag.as_str()) && !ris.all(&[tag.as_str()]).is_empty();
    Record {
        label,
        citekey,
        source_type: if ris_type.is_empty() { "(none)".to_string() } else { ris_type },
        data,
        tags: tags(ris.all(&["KW"]).iter().flat_map(|k| k.split(';')).filter_map(filled).collect()),
        attachments,
        notes: texts(&["N1"]),
        unmapped: ris.tags.iter().map(|(tag, _)| tag).filter(is_unknown).cloned().collect(),
        ..Record::default()
    }
}

/// The records of a RIS file. One whose `ID` an earlier one has is named and skipped.
pub fn parse_ris(text: &str) -> Parsed {
    let (read, mut diagnostics) = parse_ris_records(text);
    let mut records = Vec::with_capacity(read.len());
    let mut seen = HashSet::new();
    for (i, ris) in read.iter().enumerate() {
        let record = ris_to_record(ris, i + 1, &mut diagnostics);
        if record.citekey.as_ref().is_some_and(|key| !seen.insert(key.to_lowercase())) {
            let problem = tr(
                "ID used by an earlier record; the one on line {} is skipped",
                "ID déjà pris par une référence précédente ; celle de la ligne {} est ignorée",
            );
            diagnostics.push(Diagnostic::new(record.label, fill(problem, &[&ris.line.to_string()])));
            continue;
        }
        records.push(record);
    }
    Parsed { records, diagnostics, collections: Vec::new() }
}
