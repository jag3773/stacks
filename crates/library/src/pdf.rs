use std::collections::HashMap;

use logic::lang::tr;

use crate::traits::LibraryError;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextItem {
    pub text: String,
    pub transform: [f64; 6],
    pub width: f64,
    pub height: f64,
    pub ends_line: bool,
    pub font: usize,
}

pub type FontWidths = HashMap<usize, HashMap<char, f64>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawAnnotation {
    pub index: usize,
    pub subtype: String,
    pub rect: [f64; 4],
    pub quads: Vec<[f64; 8]>,
    pub color: Option<[u8; 3]>,
    pub contents: String,
    pub in_reply_to: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPage {
    pub number: usize,
    pub label: Option<String>,
    pub annotations: Vec<RawAnnotation>,
    pub items: Vec<TextItem>,
    pub widths: FontWidths,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPdf {
    pub page_count: usize,
    pub pages: Vec<AnnotatedPage>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    pub title: Option<String>,
    pub author: Option<String>,
    pub creator: Option<String>,
    pub created: Option<String>,
    pub pages: Vec<Vec<TextItem>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfReadError {
    Encrypted,
    Unreadable(String),
}

impl PdfReadError {
    pub fn message(&self, name: &str) -> String {
        match self {
            PdfReadError::Encrypted => {
                let why = tr(
                    "is password-protected; remove the password to extract annotations.",
                    "est protégé par un mot de passe ; retirez-le pour extraire les annotations.",
                );
                format!("{name} {why}")
            }
            PdfReadError::Unreadable(why) => {
                format!("{name} {} ({why}).", tr("couldn't be read as a PDF", "n'a pas pu être lu comme un PDF"))
            }
        }
    }

    pub fn into_library_error(self, name: &str) -> LibraryError {
        LibraryError::Invalid(self.message(name))
    }
}

pub trait PdfReader: Send + Sync {
    fn opening(&self, pdf: &[u8], pages: usize) -> Result<Opening, PdfReadError>;
    fn annotations(&self, pdf: &[u8]) -> Result<AnnotatedPdf, PdfReadError>;
}
