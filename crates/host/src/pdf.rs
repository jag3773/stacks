//! PDFium as the library's reader of PDFs. It serves one thread at a time, whoever asks.

use library::pdf::{AnnotatedPage, AnnotatedPdf, Opening, PdfReadError, PdfReader, RawAnnotation, TextItem};
use logic::lang::tr;
use pdf::PdfError;

/// The program says where the PDFium library is, if it is not beside it: `pdf::use_library`.
pub struct Pdfium;

impl PdfReader for Pdfium {
    fn opening(&self, bytes: &[u8], pages: usize) -> Result<Opening, PdfReadError> {
        let read = pdf::first_pages(bytes, pages).map_err(unread)?;
        let info = read.info;
        Ok(Opening {
            title: info.title,
            author: info.author,
            creator: info.creator,
            created: info.created,
            pages: read.pages.into_iter().map(|items| items.into_iter().map(item).collect()).collect(),
        })
    }

    fn annotations(&self, bytes: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        let read = pdf::annotations(bytes).map_err(unread)?;
        Ok(AnnotatedPdf { page_count: read.page_count, pages: read.pages.into_iter().map(page).collect() })
    }
}

fn unread(e: PdfError) -> PdfReadError {
    PdfReadError::Unreadable(match e {
        PdfError::Encrypted => return PdfReadError::Encrypted,
        PdfError::Corrupt => tr("not a readable PDF", "PDF illisible").to_string(),
        PdfError::Page(n) => tr("page {} is damaged", "la page {} est abîmée").replace("{}", &n.to_string()),
        PdfError::NoLibrary(why) => {
            let missing = tr(
                "PDFium, which reads PDFs, is missing from this installation",
                "PDFium, qui lit les PDF, manque dans cette installation",
            );
            format!("{missing} ({why})")
        }
    })
}

fn item(i: pdf::TextItem) -> TextItem {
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
