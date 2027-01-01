//! The text of the pages, to search in. Unlike `segment`, which cuts it as PDF.js does for the notes, this is the
//! text as it is read: PDFium puts right-to-left lines in order, and adds the spaces and the line ends.

use crate::{
    PdfError, engine,
    handles::{Document, Page},
};

/// Some pages of a document.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesText {
    /// How many pages the document has.
    pub page_count: usize,
    /// The text of each page asked for, its lines ended by `\n`. Empty for a page that is a picture, or damaged.
    pub pages: Vec<String>,
}

/// The text of `count` pages from `from`, counted from 0. Whoever else reads a PDF waits until they are read: ask for a
/// few at a time.
pub fn pages_text(pdf: &[u8], from: usize, count: usize) -> Result<PagesText, PdfError> {
    engine::with(|api| {
        let doc = Document::open(api, pdf)?;
        let page_count = doc.page_count();
        let to = from.saturating_add(count).min(page_count);
        let pages = (from..to).map(|n| doc.page(n).map_or_else(|_| String::new(), |page| text(&page))).collect();
        Ok(PagesText { page_count, pages })
    })
}

fn text(page: &Page) -> String {
    let Some(read) = page.text() else { return String::new() };
    let mut out = String::new();
    for code in read.codes() {
        match code {
            // PDFium gives a hyphen that cuts a word at the end of a line as U+0002, and the line end is lost.
            2 | 0xfffe => out.push_str("-\n"),
            // A line ends with `\r\n`.
            0 | 13 | 0xffff => {}
            code => out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)),
        }
    }
    // The last line has no end, and the next page goes on from it.
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}
