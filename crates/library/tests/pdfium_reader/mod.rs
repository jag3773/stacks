//! PDFium as the library's reader of annotations.

use library::pdf::{AnnotatedPage, AnnotatedPdf, Opening, PdfReadError, PdfReader, RawAnnotation, TextItem};

/// As the app does: the same shapes, from one crate to the other.
pub fn item(i: pdf::TextItem) -> TextItem {
    let pdf::TextItem { text, transform, width, height, ends_line, font } = i;
    TextItem { text, transform, width, height, ends_line, font }
}

fn page(p: pdf::AnnotatedPage) -> AnnotatedPage {
    let annotation = |a: pdf::RawAnnotation| RawAnnotation {
        index: a.index,
        subtype: a.subtype.to_string(),
        rect: a.rect,
        quads: a.quads,
        color: a.color,
        contents: a.contents,
        in_reply_to: a.in_reply_to,
    };
    AnnotatedPage {
        number: p.number,
        label: p.label,
        annotations: p.annotations.into_iter().map(annotation).collect(),
        items: p.items.into_iter().map(item).collect(),
        widths: p.widths,
    }
}

pub struct Pdfium;

impl PdfReader for Pdfium {
    fn opening(&self, _: &[u8], _: usize) -> Result<Opening, PdfReadError> {
        unreachable!("the front page is not asked for")
    }
    fn annotations(&self, bytes: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        let read = pdf::annotations(bytes).unwrap();
        Ok(AnnotatedPdf { page_count: read.page_count, pages: read.pages.into_iter().map(page).collect() })
    }
}
