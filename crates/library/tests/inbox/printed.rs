//! A real PDF through the inbox, read by PDFium: the last case of `pdffront.test.ts`.

#[path = "../../../pdf/tests/common/mod.rs"]
mod made;

use made::{Options, PageOf, Text, build_pdf, pdfium, text};

use super::*;

/// The app's reader, as far as the inbox needs it.
struct Pdfium;

impl PdfReader for Pdfium {
    fn opening(&self, bytes: &[u8], pages: usize) -> Result<Opening, PdfReadError> {
        let read = pdf::first_pages(bytes, pages).map_err(|e| PdfReadError::Unreadable(e.to_string()))?;
        let item = |i: pdf::TextItem| TextItem {
            text: i.text,
            transform: i.transform,
            width: i.width,
            height: i.height,
            ends_line: i.ends_line,
            font: i.font,
        };
        let pages = read.pages.into_iter().map(|items| items.into_iter().map(item).collect()).collect();
        let pdf::PdfInfo { title, author, creator, created, .. } = read.info;
        Ok(Opening { title, author, creator, created, pages })
    }

    fn annotations(&self, _: &[u8]) -> Result<AnnotatedPdf, PdfReadError> {
        Ok(AnnotatedPdf::default())
    }
}

#[test]
fn a_document_printed_from_a_browser_is_filed_with_its_author_date_address_and_day() {
    if !pdfium() {
        return;
    }
    let creator = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0";
    let url = "https://docs.example.org/document/d/1AbCdEf/mobilebasic";
    let footer = format!("{url} 1/3");
    let body: Vec<String> =
        (0..12).map(|i| format!("Translation agencies who take part in the forum, line {i}.")).collect();
    let sized = |x, y, size, t| Text { size, ..text(x, y, t) };
    let mut lines = vec![
        sized(72., 665., 14., "Translation Quality Standards Comparison Chart"),
        sized(72., 649., 14., "Marta Gonzalez"),
        sized(72., 632., 14., "Feb 9, 2026"),
    ];
    lines.extend(body.iter().enumerate().map(|(i, t)| sized(72., 560. - i as f64 * 14., 11., t)));
    lines.push(sized(20., 17., 8., &footer));
    let info = &[("Title", "Standards Compared"), ("Creator", creator), ("CreationDate", "D:20261120190433+00'00'")];
    let bytes = build_pdf(&[PageOf { text: lines, annots: Vec::new() }], &Options { info, ..Options::default() });

    let s = setup_with(&[], Arc::new(Pdfium), |_| {});
    s.vault.disk.put("Inbox/Standards.pdf", bytes);
    let note = s.filed("Inbox/Standards.pdf");
    let get = |key| s.prop(&note, key);
    assert_eq!((get("title"), get("type")), ("Standards Compared".into(), "document".into()));
    assert_eq!(s.list(&note, "authors"), ["[[Marta Gonzalez]]"]);
    assert_eq!((get("published"), get("year")), ("2026-02-09".into(), "2026".into()));
    assert_eq!((get("url"), get("accessed")), (url.into(), "2026-11-20".into()));
    assert!(get("citekey").starts_with("gonzalez") && get("citekey").ends_with("2026"));
}
