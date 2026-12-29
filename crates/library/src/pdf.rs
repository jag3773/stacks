//! What the library needs of a PDF, and the door it comes through. The app opens it with `crates/pdf`,
//! whose types have the same shape; the library itself must build where PDFium cannot run.

use std::collections::HashMap;

use logic::lang::tr;

use crate::traits::LibraryError;

/// A piece of text drawn in one go, as PDF.js cuts it. An item can be empty, only to end a line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextItem {
    pub text: String,
    /// The text matrix times the font size, then the position: `[a, b, c, d, x, y]`.
    pub transform: [f64; 6],
    pub width: f64,
    pub height: f64,
    /// The last item of its line.
    pub ends_line: bool,
    /// The font, to find its widths.
    pub font: usize,
}

/// The width of each character of a font; only their proportions matter.
pub type FontWidths = HashMap<usize, HashMap<char, f64>>;

/// An annotation as the PDF gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawAnnotation {
    /// What `in_reply_to` calls it, on its page.
    pub index: usize,
    /// "Highlight", "Text", "Ink"…
    pub subtype: String,
    /// Left, bottom, right, top.
    pub rect: [f64; 4],
    /// Four corners `x, y` for each piece of line it covers, in any order.
    pub quads: Vec<[f64; 8]>,
    pub color: Option<[u8; 3]>,
    pub contents: String,
    pub in_reply_to: Option<usize>,
}

/// A page that has annotations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPage {
    /// Counted from 1.
    pub number: usize,
    /// The page's name in the PDF, such as "iv".
    pub label: Option<String>,
    pub annotations: Vec<RawAnnotation>,
    pub items: Vec<TextItem>,
    pub widths: FontWidths,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPdf {
    pub page_count: usize,
    /// The pages that have annotations; the others may be left out.
    pub pages: Vec<AnnotatedPage>,
}

/// The document's information and the text of its first pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    pub title: Option<String>,
    pub author: Option<String>,
    /// The application that made the document it was printed from.
    pub creator: Option<String>,
    /// The day it was made, as written: `D:YYYYMMDDHHmmSS…`.
    pub created: Option<String>,
    pub pages: Vec<Vec<TextItem>>,
}

/// Why a PDF gave nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfReadError {
    Encrypted,
    /// Damaged, or the reader is missing; the text says why.
    Unreadable(String),
}

impl PdfReadError {
    /// What to tell the user of the file called `name`.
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

/// Reads PDFs. Slow on a long document: call it off the interface's thread.
pub trait PdfReader: Send + Sync {
    /// Reads no page beyond the first `pages`.
    fn opening(&self, pdf: &[u8], pages: usize) -> Result<Opening, PdfReadError>;
    /// Every annotation of the document, with the text of the pages that have some.
    fn annotations(&self, pdf: &[u8]) -> Result<AnnotatedPdf, PdfReadError>;
}
