//! BibTeX and BibLaTeX files: the reverse of the bibliography that `export` writes. LaTeX accents and
//! common commands become Unicode; `crossref` is not followed.

mod entries;
mod files;
mod latex;
mod names;
mod reader;

use std::collections::HashSet;

use logic::lang::tr;

pub use entries::{Entry, parse_entries};
pub use files::bib_files;
pub use latex::decode_latex;
pub use names::{bib_name, bib_names};

use super::{
    ImportError, Importer,
    encoding::{decode, report_guess},
    record::{Diagnostic, Parsed, People, Record, fill, filled, first_isbn, split_keywords, tags},
};
use crate::{
    identifiers::normalize_doi,
    js::re,
    metadata::{
        dates::{parse_date, year_of},
        types::{ReferenceData, join_title},
    },
};

pub struct Bibtex;

impl Importer for Bibtex {
    fn name(&self) -> &'static str {
        "BibTeX"
    }

    fn detects(&self, bytes: &[u8], file_name: &str) -> bool {
        super::detect::format_of(bytes, file_name) == Some(super::detect::Format::Bibtex)
    }

    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError> {
        let (text, guessed) = decode(bytes);
        let mut parsed = parse_bibtex(&text);
        report_guess(guessed, &mut parsed.diagnostics);
        Ok(parsed)
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The library's type for a type of BibTeX or BibLaTeX.
fn type_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "article" => "article",
        "book" | "mvbook" | "bookinbook" | "collection" | "mvcollection" | "proceedings" | "mvproceedings"
        | "reference" | "mvreference" => "book",
        "inbook" | "incollection" | "suppbook" | "suppcollection" => "chapter",
        "inproceedings" | "conference" => "paper",
        "report" | "techreport" => "report",
        "thesis" | "phdthesis" | "mastersthesis" => "thesis",
        "online" | "electronic" | "www" => "webpage",
        "software" => "software",
        "video" | "movie" => "video",
        "audio" | "music" => "audio",
        "inreference" => "reference",
        "artwork" | "image" => "image",
        "misc" | "booklet" | "manual" | "unpublished" | "letter" | "dataset" | "patent" | "standard" | "periodical"
        | "suppperiodical" | "legislation" | "jurisdiction" | "legal" => "document",
        _ => return None,
    })
}

/// Fields taken as written, without reading LaTeX in them.
const VERBATIM: &[&str] = &["url", "doi", "file", "eprint", "pdf", "verba", "verbb", "verbc"];

/// Fields the import reads, then those that are bookkeeping and not metadata.
#[rustfmt::skip]
const KNOWN: &[&str] = &[
    "author", "editor", "translator", "title", "subtitle", "date", "year", "month", "journaltitle", "journal",
    "booktitle", "publisher", "institution", "school", "organization", "location", "address", "volume", "number",
    "issue", "pages", "edition", "series", "isbn", "issn", "doi", "url", "urldate", "langid", "language", "abstract",
    "keywords", "file", "note", "annote", "annotation", "timestamp", "creationdate", "date-added", "groups",
    "howpublished", "eprint", "eprinttype", "archiveprefix", "pdf",
    "owner", "modificationdate", "date-modified", "bdsk-url-1", "bdsk-url-2", "bdsk-file-1", "bdsk-file-2", "crossref",
];

impl Entry {
    /// The first of these fields that holds something, as text.
    fn text(&self, names: &[&str]) -> Option<String> {
        names.iter().find_map(|name| {
            let value = self.field(name)?;
            if VERBATIM.contains(name) { filled(&value.replace(['{', '}'], "")) } else { filled(&decode_latex(value)) }
        })
    }

    fn date(&self, names: &[&str]) -> Option<String> {
        parse_date(&self.text(names)?)
    }

    /// BibLaTeX's date, or BibTeX's year and month.
    fn published(&self, problem: &mut impl FnMut(String)) -> Option<String> {
        // A range is dated by its start.
        let date = self.text(&["date"]).and_then(|date| parse_date(date.split('/').next()?));
        if date.is_some() {
            return date;
        }
        let year = self.text(&["year"])?;
        let date = match self.text(&["month"]).map_or(0, |month| month_number(&month)) {
            0 => parse_date(&year),
            month => {
                let digits = re!(r"\d{4}").find(&year).map_or(year.as_str(), |digits| digits.as_str());
                parse_date(&format!("{digits}-{month:02}"))
            }
        };
        if date.is_none() {
            problem(fill(tr("year \"{}\" can't be read", "année illisible : « {} »"), &[&year]));
        }
        date
    }
}

/// The number of a month written as a number or a name; 0 when it is neither.
fn month_number(month: &str) -> usize {
    if re!(r"^\d{1,2}$").is_match(month) {
        return month.parse().unwrap_or(0);
    }
    let start: String = month.to_lowercase().chars().take(3).collect();
    MONTHS.iter().position(|name| name.to_lowercase().starts_with(&start)).map_or(0, |i| i + 1)
}

/// An entry as a record.
pub fn entry_to_record(entry: &Entry, diagnostics: &mut Vec<Diagnostic>) -> Record {
    let keyless = entry.key.is_empty();
    let line = || fill(tr("line {}", "ligne {}"), &[&entry.line.to_string()]);
    let label = if keyless { line() } else { entry.key.clone() };
    let mut problem = |what: String| diagnostics.push(Diagnostic::new(&label, what));
    let text = |names: &[&str]| entry.text(names);
    if keyless {
        problem(
            tr(
                "no citekey; one is made from the pattern in settings",
                "pas de clé de citation ; elle est formée d'après le modèle des réglages",
            )
            .to_string(),
        );
    }
    let kind = type_of(&entry.kind).unwrap_or_else(|| {
        let what = tr("entry type @{} imported as a document", "type d'entrée @{} inconnu, importé comme un document");
        problem(fill(what, &[&entry.kind]));
        "document"
    });
    let people = |role: &str| entry.field(role).map(|names| bib_names(names).0).unwrap_or_default();
    let title = join_title(&text(&["title"]).unwrap_or_default(), &text(&["subtitle"]).unwrap_or_default());
    if title.is_empty() {
        problem(tr("no title", "pas de titre").to_string());
    }
    let date = entry.published(&mut problem);
    let written_doi = text(&["doi"]);
    let doi = written_doi.as_deref().and_then(normalize_doi);
    let howpublished = text(&["howpublished"]);
    let eprint = text(&["eprint"]);
    let arxiv = text(&["eprinttype", "archiveprefix"]).is_some_and(|kind| kind.eq_ignore_ascii_case("arxiv"));
    let url = text(&["url"])
        .or_else(|| howpublished.clone().filter(|how| re!(r"^https?://\S+$").is_match(how)))
        .or_else(|| eprint.as_ref().filter(|_| arxiv).map(|id| format!("https://arxiv.org/abs/{id}")));
    if doi.is_none()
        && let Some(written) = written_doi
    {
        problem(fill(tr("doi \"{}\" isn't a DOI", "doi « {} » n'est pas un DOI"), &[&written]));
    }

    let unknown =
        |(name, value): &&(String, String)| !KNOWN.contains(&name.as_str()) && !decode_latex(value).is_empty();
    let mut unmapped: Vec<String> = entry.fields.iter().filter(unknown).map(|(name, _)| name.clone()).collect();
    if howpublished.is_some() && url != howpublished {
        unmapped.push("howpublished".to_string());
    }
    if let Some(id) = &eprint
        && !(arxiv && url.as_ref().is_some_and(|url| url.contains(id)))
    {
        unmapped.push("eprint".to_string());
    }
    let people = People {
        authors: people("author"),
        editors: people("editor"),
        translators: people("translator"),
        ..People::default()
    };
    let data = ReferenceData {
        kind: kind.to_string(),
        title,
        year: date.as_deref().and_then(year_of),
        date,
        publisher: text(&["publisher", "institution", "school", "organization"]),
        place: text(&["location", "address"]),
        journal: text(&["journaltitle", "journal", "booktitle"]),
        volume: text(&["volume"]),
        issue: text(&["number", "issue"]),
        pages: text(&["pages"]).map(|pages| re!(r"\s*[–—]\s*").replace_all(&pages, "-").into_owned()),
        edition: text(&["edition"]),
        series: text(&["series"]),
        language: text(&["langid", "language"]),
        isbn: text(&["isbn"]).as_deref().and_then(first_isbn),
        issn: text(&["issn"]),
        doi,
        url,
        accessed: entry.date(&["urldate"]),
        abstract_text: text(&["abstract"]),
        source: "BibTeX".to_string(),
        ..people.into_data()
    };
    let list = |name: &str| text(&[name]).map(|list| split_keywords(&list)).unwrap_or_default();
    // The usual field, then that of BibDesk.
    let mut attachments = entry.field("file").map(bib_files).unwrap_or_default();
    attachments.extend(text(&["pdf"]));
    Record {
        label,
        citekey: (!keyless).then(|| entry.key.clone()),
        source_type: format!("@{}", entry.kind),
        data,
        tags: tags(list("keywords")),
        collections: list("groups"),
        attachments,
        added: entry.date(&["date-added", "creationdate", "timestamp"]),
        notes: ["note", "annote", "annotation"].iter().filter_map(|name| text(&[name])).collect(),
        unmapped,
        ..Record::default()
    }
}

/// The records of a BibTeX or BibLaTeX file. An entry that is not well formed, or whose key an earlier one
/// has, is named and skipped.
pub fn parse_bibtex(text: &str) -> Parsed {
    let (entries, mut diagnostics) = parse_entries(text);
    let mut records = Vec::with_capacity(entries.len());
    let mut seen = HashSet::new();
    for entry in entries {
        if !entry.key.is_empty() && !seen.insert(entry.key.to_lowercase()) {
            let problem = tr(
                "key used by an earlier entry; the one on line {} is skipped",
                "clé déjà prise par une entrée précédente ; celle de la ligne {} est ignorée",
            );
            diagnostics.push(Diagnostic::new(entry.key, fill(problem, &[&entry.line.to_string()])));
            continue;
        }
        records.push(entry_to_record(&entry, &mut diagnostics));
    }
    Parsed { records, diagnostics, collections: Vec::new() }
}
