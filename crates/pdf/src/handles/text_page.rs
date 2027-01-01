//! The characters of a page, as PDFium finds them.

use std::marker::PhantomData;

use pdfium_render::prelude::*;

use super::{Api, Page};

pub struct TextPage<'a> {
    api: Api<'a>,
    raw: FPDF_TEXTPAGE,
    page: PhantomData<&'a Page<'a>>,
}

/// A character of the page. `object` and `font` are only good to compare, and to ask `advance`.
pub struct Char {
    pub code: u32,
    pub object: usize,
    pub font: usize,
    pub size: f64,
    pub origin: [f64; 2],
    /// The text matrix, without the font size: `[a, b, c, d]`.
    pub matrix: [f64; 4],
    /// The width and the height of its box, as tall as the font.
    pub loose_box: [f64; 2],
}

impl<'a> TextPage<'a> {
    pub fn of(page: &'a Page<'a>) -> Option<TextPage<'a>> {
        // SAFETY: the page is open, and the text page borrows it; a null handle is not kept.
        let raw = unsafe { page.api.FPDFText_LoadPage(page.raw) };
        (!raw.is_null()).then_some(TextPage { api: page.api, raw, page: PhantomData })
    }

    /// The characters drawn on the page. Those PDFium adds, spaces and line ends, are left out.
    pub fn chars(&self) -> impl Iterator<Item = Char> {
        // SAFETY: the text page is open.
        let count = unsafe { self.api.FPDFText_CountChars(self.raw) };
        (0..count).filter_map(|i| self.char(i))
    }

    /// The code of every character in reading order, with the spaces and the line ends PDFium adds.
    pub fn codes(&self) -> impl Iterator<Item = u32> {
        // SAFETY: the text page is open.
        let count = unsafe { self.api.FPDFText_CountChars(self.raw) };
        // SAFETY: the text page is open and `i` is below its count.
        (0..count).map(|i| unsafe { self.api.FPDFText_GetUnicode(self.raw, i) })
    }

    fn char(&self, i: i32) -> Option<Char> {
        let (api, raw) = (self.api, self.raw);
        // SAFETY: the text page is open and `i` is below its count.
        let (object, generated) = unsafe { (api.FPDFText_GetTextObject(raw, i), api.FPDFText_IsGenerated(raw, i)) };
        if object.is_null() || generated == 1 {
            return None;
        }
        let (mut x, mut y) = (0., 0.);
        let mut m = FS_MATRIX { a: 0., b: 0., c: 0., d: 0., e: 0., f: 0. };
        let mut r = FS_RECTF { left: 0., top: 0., right: 0., bottom: 0. };
        // SAFETY: the text page is open, `i` is below its count, and each call has its own value to
        // write to. `object` is a text object of the page and is not null.
        let (code, size, font) = unsafe {
            api.FPDFText_GetCharOrigin(raw, i, &mut x, &mut y);
            api.FPDFText_GetMatrix(raw, i, &mut m);
            api.FPDFText_GetLooseCharBox(raw, i, &mut r);
            (api.FPDFText_GetUnicode(raw, i), api.FPDFText_GetFontSize(raw, i), api.FPDFTextObj_GetFont(object))
        };
        Some(Char {
            code,
            object: object as usize,
            font: font as usize,
            size,
            origin: [x, y],
            matrix: [m.a, m.b, m.c, m.d].map(f64::from),
            loose_box: [r.right - r.left, r.top - r.bottom].map(f64::from),
        })
    }

    /// The width the font gives a character, in thousandths of its size. Zero when it does not know.
    pub fn advance(&self, char: &Char, code: u32) -> f64 {
        let mut width = 0f32;
        // SAFETY: the font belongs to an object of the open page, PDFium refuses a null one, and
        // `width` is there to write to.
        unsafe { self.api.FPDFFont_GetGlyphWidth(char.font as FPDF_FONT, code, 1000., &mut width) };
        width.into()
    }
}

impl Drop for TextPage<'_> {
    fn drop(&mut self) {
        // SAFETY: open until here.
        unsafe { self.api.FPDFText_ClosePage(self.raw) }
    }
}
