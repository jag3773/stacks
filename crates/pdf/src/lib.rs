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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PdfError {
    Corrupt,
    Encrypted,
    Page(usize),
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdfInfo {
    pub title: Option<String>,
    pub author: Option<String>,
    pub creator: Option<String>,
    pub created: Option<String>,
    pub page_count: usize,
    pub encrypted: bool,
}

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

#[derive(Clone, Debug, PartialEq)]
pub struct RawAnnotation {
    pub index: usize,
    pub subtype: &'static str,
    pub rect: [f64; 4],
    pub quads: Vec<[f64; 8]>,
    pub color: Option<[u8; 3]>,
    pub contents: String,
    pub in_reply_to: Option<usize>,
    pub author: Option<String>,
    pub modified: Option<String>,
    pub name: Option<String>,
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
    pub info: PdfInfo,
    pub pages: Vec<Vec<TextItem>>,
}

pub fn info(pdf: &[u8]) -> Result<PdfInfo, PdfError> {
    engine::with(|api| Ok(info_of(&Document::open(api, pdf)?)))
}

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
