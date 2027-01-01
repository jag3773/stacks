use crate::{
    PdfError, engine,
    handles::{Document, Page},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PagesText {
    pub page_count: usize,
    pub pages: Vec<String>,
}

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
            2 | 0xfffe => out.push_str("-\n"),
            0 | 13 | 0xffff => {}
            code => out.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)),
        }
    }
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}
