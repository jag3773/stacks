//! Reading a bibliography from another program: one file for each format, each an `Importer`. Every
//! format gives the same `Record`s, and `plan` decides what they become, whatever the file was.
//!
//! The files come from anywhere: a record that cannot be read is named, with its line, and the others are
//! kept.

pub mod bibtex;
pub mod csljson;
pub mod detect;
pub(crate) mod encoding;
pub(crate) mod json;
pub mod plan;
pub mod record;
pub mod ris;
pub mod undo;

use std::fmt;

use logic::lang::tr;

pub use detect::detect;
pub use record::{Diagnostic, Parsed, Record, Tag};

use crate::traits::LibraryError;

/// A format the library reads.
pub trait Importer: Sync {
    /// "BibTeX", "Zotero": names the source of an import in messages and reports.
    fn name(&self) -> &'static str;

    /// The file is of this format, from its content first and then its name.
    fn detects(&self, bytes: &[u8], file_name: &str) -> bool;

    /// The records of the file, and what is wrong with those that have a problem. An error only when
    /// nothing of the file can be used.
    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError>;

    /// The file is a whole library: a note linked to it whose source it does not hold was deleted there.
    /// Other files are often a part of one.
    fn whole_library(&self) -> bool {
        false
    }
}

/// Why nothing of a file could be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    /// Not JSON; the text says where it stops being so.
    Json(String),
    /// JSON, but not a list of CSL items.
    NotCslJson,
    /// JSON, but not an export of Better BibTeX.
    NotZotero,
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ImportError::Json(why) => write!(f, "{}: {why}", tr("Not valid JSON", "JSON non valide")),
            ImportError::NotCslJson => f.write_str(tr(
                "Not CSL-JSON: expected a list of items.",
                "Ce n'est pas du CSL-JSON : une liste de références est attendue.",
            )),
            ImportError::NotZotero => f.write_str(tr(
                "Not a Better BibTeX JSON export (export with the \"Better BibTeX JSON\" format).",
                "Ce n'est pas un export Better BibTeX JSON (exportez au format « Better BibTeX JSON »).",
            )),
        }
    }
}

impl std::error::Error for ImportError {}

impl From<ImportError> for LibraryError {
    fn from(e: ImportError) -> Self {
        LibraryError::Invalid(e.to_string())
    }
}
