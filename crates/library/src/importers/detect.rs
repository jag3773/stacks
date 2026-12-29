//! Which format a file is.

use super::{Importer, bibtex::Bibtex, csljson::CslJson, encoding::decode, ris::Ris};
use crate::{js::re, zotero::Zotero};

/// Extensions offered when a file is chosen.
pub const IMPORT_EXTENSIONS: &[&str] = &["json", "bib", "biblatex", "bibtex", "ris", "txt"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    CslJson,
    Bibtex,
    Ris,
    /// A Better BibTeX JSON export, which also has collections.
    Zotero,
}

impl Format {
    pub fn importer(self) -> &'static dyn Importer {
        match self {
            Format::CslJson => &CslJson,
            Format::Bibtex => &Bibtex,
            Format::Ris => &Ris,
            Format::Zotero => &Zotero,
        }
    }
}

/// The format of a file: from its content first, since an export is often named `.txt`, then from its
/// extension.
pub fn format_of(bytes: &[u8], file_name: &str) -> Option<Format> {
    let (text, _) = decode(bytes);
    let text = text.trim_start_matches(crate::js::is_space);
    if text.starts_with(['[', '{']) {
        let zotero = text.starts_with('{')
            && re!(r#""items"\s*:\s*\["#).is_match(text)
            && re!(r#""itemType"\s*:"#).is_match(text);
        return Some(if zotero { Format::Zotero } else { Format::CslJson });
    }
    if re!(r"(?m)(?:^|\r)TY\s{1,2}-").is_match(text) {
        return Some(Format::Ris);
    }
    if re!(r"(?m)(?:^|\r)\s*@[a-zA-Z]+\s*[{(]").is_match(text) {
        return Some(Format::Bibtex);
    }
    match file_name.rsplit('.').next().unwrap_or_default().to_lowercase().as_str() {
        "json" => Some(Format::CslJson),
        "bib" | "biblatex" | "bibtex" => Some(Format::Bibtex),
        "ris" => Some(Format::Ris),
        _ => None,
    }
}

/// The importer that reads a file; `None` when it is not a bibliography.
pub fn detect(bytes: &[u8], file_name: &str) -> Option<&'static dyn Importer> {
    format_of(bytes, file_name).map(Format::importer)
}
