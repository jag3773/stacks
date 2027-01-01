//! What a PDF holds, read by PDFium: its text, its annotations, its information. Data in, plain data
//! out: nothing here knows of a vault or a note.
//!
//! The plugin reads PDFs with PDF.js, and both programs must write the same section in a note. So the
//! annotations and the pieces of text come out as PDF.js gives them, differences included.
//!
//! PDFium is a C library that serves one thread at a time: every call goes through one lock
//! (`engine`), and through the wrappers of `handles`, the only module with `unsafe`.
//! It is loaded when the first PDF is read; without it, every read is `PdfError::NoLibrary`.

#![deny(clippy::undocumented_unsafe_blocks)]

mod annotations;
mod engine;
mod glyphs;
mod handles;
mod reading;
mod segment;

use std::{collections::HashMap, fmt};

pub use engine::{library_name, use_library};
pub use reading::{PagesText, pages_text};

use handles::Document;

/// Why a PDF could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfError {
    /// The bytes are not a PDF, or one too damaged to open.
    Corrupt,
    /// It asks for a password, or is protected in a way PDFium does not know.
    Encrypted,
    /// The file opens, but this page (counted from 1) does not.
    Page(usize),
    /// PDFium itself is missing or does not load; the text says where it was looked for.
    NoLibrary(String),
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::Corrupt => write!(f, "not a readable PDF"),
            PdfError::Encrypted => write!(f, "protected by a password"),
            PdfError::Page(n) => write!(f, "page {n} is damaged"),
            PdfError::NoLibrary(why) => write!(f, "PDFium was not found: {why}"),
        }
    }
}

impl std::error::Error for PdfError {}

/// What the document says of itself. An empty text is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    /// The application that made the document it was printed from.
    pub creator: Option<String>,
    /// The day it was made, as written: `D:YYYYMMDDHHmmSS…`.
    pub created: Option<String>,
    pub page_count: usize,
    /// Protected, though it opens without a password: printing or copying may be refused.
    pub encrypted: bool,
}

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
    /// The font, as a number that has a meaning within one read only.
    pub font: usize,
}

/// The width of each character of a font, in thousandths of its size.
pub type FontWidths = HashMap<usize, HashMap<char, f64>>;

/// An annotation as PDF.js lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct RawAnnotation {
    /// Its place in the page's list; `in_reply_to` names another by it.
    pub index: usize,
    /// "Highlight", "Text", "Ink"…
    pub subtype: &'static str,
    /// Left, bottom, right, top.
    pub rect: [f64; 4],
    /// Four corners `x, y` for each piece of line it covers, in any order.
    pub quads: Vec<[f64; 8]>,
    pub color: Option<[u8; 3]>,
    pub contents: String,
    pub in_reply_to: Option<usize>,
    pub author: Option<String>,
    /// The day it was changed, as written: `D:YYYYMMDDHHmmSS…`.
    pub modified: Option<String>,
    pub name: Option<String>,
}

/// A page that has annotations.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPage {
    /// Counted from 1.
    pub number: usize,
    /// The page's name in the PDF, such as "iv".
    pub label: Option<String>,
    pub annotations: Vec<RawAnnotation>,
    /// The page's text: empty when it only has links and form fields, which nobody reads text under.
    pub items: Vec<TextItem>,
    pub widths: FontWidths,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotatedPdf {
    pub page_count: usize,
    /// Only the pages that have annotations.
    pub pages: Vec<AnnotatedPage>,
}

/// The document's information and the text of its first pages.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opening {
    pub info: PdfInfo,
    pub pages: Vec<Vec<TextItem>>,
}

pub fn info(pdf: &[u8]) -> Result<PdfInfo, PdfError> {
    engine::with(|api| Ok(info_of(&Document::open(api, pdf)?)))
}

/// Reads no page beyond the first `pages`, however long the document.
pub fn first_pages(pdf: &[u8], pages: usize) -> Result<Opening, PdfError> {
    engine::with(|api| {
        let doc = Document::open(api, pdf)?;
        let info = info_of(&doc);
        let read = |n| {
            let page = doc.page(n)?;
            Ok(segment::items(&glyphs::read(&page), &page.view()))
        };
        let pages = (0..pages.min(info.page_count)).map(read).collect::<Result<_, _>>()?;
        Ok(Opening { info, pages })
    })
}

/// Every annotation of the document, with the text of the pages that have some.
pub fn annotations(pdf: &[u8]) -> Result<AnnotatedPdf, PdfError> {
    engine::with(|api| {
        let doc = Document::open(api, pdf)?;
        let mut out = AnnotatedPdf { page_count: doc.page_count(), pages: Vec::new() };
        for n in 0..out.page_count {
            let page = doc.page(n)?;
            let annotations = annotations::read(&page);
            if annotations.is_empty() {
                continue;
            }
            let mut found = AnnotatedPage { number: n + 1, label: doc.label(n), annotations, ..Default::default() };
            if found.annotations.iter().any(|a| !matches!(a.subtype, "Link" | "Widget" | "Popup")) {
                let glyphs = glyphs::read(&page);
                found.items = segment::items(&glyphs, &page.view());
                found.widths = glyphs::widths(&glyphs);
            }
            out.pages.push(found);
        }
        Ok(out)
    })
}

fn info_of(doc: &Document) -> PdfInfo {
    let field = |tag| Some(doc.meta(tag).trim().to_string()).filter(|s| !s.is_empty());
    PdfInfo {
        title: field("Title"),
        author: field("Author"),
        creator: field("Creator"),
        created: field("CreationDate"),
        page_count: doc.page_count(),
        encrypted: doc.is_protected(),
    }
}
