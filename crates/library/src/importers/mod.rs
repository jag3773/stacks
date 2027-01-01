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

pub trait Importer: Sync {
    fn name(&self) -> &'static str;

    fn detects(&self, bytes: &[u8], file_name: &str) -> bool;

    fn parse(&self, bytes: &[u8]) -> Result<Parsed, ImportError>;

    fn whole_library(&self) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImportError {
    Json(String),
    NotCslJson,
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
