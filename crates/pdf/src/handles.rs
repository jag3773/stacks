//! PDFium's handles, each closed when dropped and none outliving what it came from. The calls are safe
//! here because `engine::with` lends the bindings to one thread at a time, and a handle borrows them.
//!
//! These are the raw bindings on purpose: the colour calls of pdfium-render's own annotation types pass
//! an annotation where PDFium expects an object of the page, and crash.

mod text_page;

use std::{ffi::c_ulong, marker::PhantomData, ptr};

use pdfium_render::prelude::*;

pub use text_page::{Char, TextPage};

use crate::PdfError;

type Api<'a> = &'a dyn PdfiumLibraryBindings;

/// A text PDFium writes into a buffer: asked twice, first for its length in bytes.
fn text(mut write: impl FnMut(*mut u16, c_ulong) -> c_ulong) -> String {
    let bytes = write(ptr::null_mut(), 0);
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(2)];
    if buffer.len() <= 1 {
        return String::new();
    }
    write(buffer.as_mut_ptr(), bytes);
    let end = buffer.iter().rposition(|unit| *unit != 0).map_or(0, |last| last + 1);
    String::from_utf16_lossy(&buffer[..end])
}

pub struct Document<'a> {
    api: Api<'a>,
    raw: FPDF_DOCUMENT,
    /// PDFium reads the bytes as it goes, until the document is closed.
    bytes: PhantomData<&'a [u8]>,
}

impl<'a> Document<'a> {
    pub fn open(api: Api<'a>, bytes: &'a [u8]) -> Result<Document<'a>, PdfError> {
        // SAFETY: `bytes` lives as long as the document (`'a`), and a null handle is not kept.
        let raw = unsafe { api.FPDF_LoadMemDocument64(bytes, None) };
        if !raw.is_null() {
            return Ok(Document { api, raw, bytes: PhantomData });
        }
        // SAFETY: reads the error of the call above, on the same thread.
        match unsafe { api.FPDF_GetLastError() } {
            // FPDF_ERR_PASSWORD, FPDF_ERR_SECURITY.
            4 | 5 => Err(PdfError::Encrypted),
            _ => Err(PdfError::Corrupt),
        }
    }

    pub fn page_count(&self) -> usize {
        // SAFETY: the document is open.
        unsafe { self.api.FPDF_GetPageCount(self.raw) }.try_into().unwrap_or(0)
    }

    /// Whether the document has a protection, even one that lets it be opened.
    pub fn is_protected(&self) -> bool {
        // SAFETY: the document is open.
        unsafe { self.api.FPDF_GetSecurityHandlerRevision(self.raw) != -1 }
    }

    pub fn meta(&self, tag: &str) -> String {
        // SAFETY: the document is open; PDFium writes at most `size` bytes.
        text(|to, size| unsafe { self.api.FPDF_GetMetaText(self.raw, tag, to.cast(), size) })
    }

    pub fn label(&self, page: usize) -> Option<String> {
        // SAFETY: the document is open; PDFium checks the page number and writes at most `size` bytes.
        let label = text(|to, size| unsafe { self.api.FPDF_GetPageLabel(self.raw, page as i32, to.cast(), size) });
        Some(label).filter(|label| !label.is_empty())
    }

    /// A page, counted from 0.
    pub fn page(&self, n: usize) -> Result<Page<'_>, PdfError> {
        // SAFETY: the document is open; PDFium checks the page number, and a null handle is not kept.
        let raw = unsafe { self.api.FPDF_LoadPage(self.raw, n as i32) };
        if raw.is_null() { Err(PdfError::Page(n + 1)) } else { Ok(Page { api: self.api, raw }) }
    }
}

impl Drop for Document<'_> {
    fn drop(&mut self) {
        // SAFETY: open until here, and every page borrows the document, so all are closed.
        unsafe { self.api.FPDF_CloseDocument(self.raw) }
    }
}

pub struct Page<'a> {
    api: Api<'a>,
    raw: FPDF_PAGE,
}

impl Page<'_> {
    /// The visible part of the page: left, bottom, right, top.
    pub fn view(&self) -> [f64; 4] {
        let mut r = FS_RECTF { left: 0., top: 0., right: 0., bottom: 0. };
        // SAFETY: the page is open, `r` is a rectangle to write to.
        unsafe { self.api.FPDF_GetPageBoundingBox(self.raw, &mut r) };
        [r.left, r.bottom, r.right, r.top].map(f64::from)
    }

    pub fn annotation_count(&self) -> usize {
        // SAFETY: the page is open.
        unsafe { self.api.FPDFPage_GetAnnotCount(self.raw) }.try_into().unwrap_or(0)
    }

    pub fn annotation(&self, index: usize) -> Option<Annotation<'_>> {
        // SAFETY: the page is open; PDFium checks the index.
        self.keep(unsafe { self.api.FPDFPage_GetAnnot(self.raw, index as i32) })
    }

    fn keep(&self, raw: FPDF_ANNOTATION) -> Option<Annotation<'_>> {
        (!raw.is_null()).then_some(Annotation { page: self, raw })
    }

    /// The objects that draw the page, those inside forms included, in the order they are drawn. The
    /// numbers only serve to know an object again.
    pub fn drawing_order(&self) -> Vec<usize> {
        /// FPDF_PAGEOBJ_FORM
        const FORM: i32 = 5;
        // SAFETY: the page is open; PDFium checks the index.
        let top = |i| unsafe { self.api.FPDFPage_GetObject(self.raw, i) };
        // SAFETY: the page is open.
        let count = unsafe { self.api.FPDFPage_CountObjects(self.raw) };
        let mut todo: Vec<FPDF_PAGEOBJECT> = (0..count).rev().map(top).collect();
        let mut out = Vec::new();
        while let Some(object) = todo.pop() {
            if object.is_null() {
                continue;
            }
            // SAFETY: `object` is not null and belongs to the open page.
            if unsafe { self.api.FPDFPageObj_GetType(object) } != FORM {
                out.push(object as usize);
                continue;
            }
            // SAFETY: `object` is a form of the open page.
            let count = unsafe { self.api.FPDFFormObj_CountObjects(object) };
            // SAFETY: `object` is a form of the open page; PDFium checks the index.
            let child = |i| unsafe { self.api.FPDFFormObj_GetObject(object, i as c_ulong) };
            todo.extend((0..count).rev().map(child));
        }
        out
    }

    pub fn text(&self) -> Option<TextPage<'_>> {
        TextPage::of(self)
    }
}

impl Drop for Page<'_> {
    fn drop(&mut self) {
        // SAFETY: open until here; its annotations and text borrow it, so all are closed.
        unsafe { self.api.FPDF_ClosePage(self.raw) }
    }
}

pub struct Annotation<'a> {
    page: &'a Page<'a>,
    raw: FPDF_ANNOTATION,
}

impl Annotation<'_> {
    /// The kind of annotation, by the number of PDFium's `fpdf_annot.h`.
    pub fn subtype(&self) -> i32 {
        // SAFETY: the annotation is open.
        unsafe { self.page.api.FPDFAnnot_GetSubtype(self.raw) }
    }

    pub fn flags(&self) -> i32 {
        // SAFETY: the annotation is open.
        unsafe { self.page.api.FPDFAnnot_GetFlags(self.raw) }
    }

    pub fn has(&self, key: &str) -> bool {
        // SAFETY: the annotation is open.
        unsafe { self.page.api.FPDFAnnot_HasKey(self.raw, key) != 0 }
    }

    /// A text of the annotation's dictionary, empty when the key is absent or holds something else.
    pub fn text(&self, key: &str) -> String {
        // SAFETY: the annotation is open; PDFium writes at most `size` bytes.
        text(|to, size| unsafe { self.page.api.FPDFAnnot_GetStringValue(self.raw, key, to, size) })
    }

    /// Left, bottom, right, top.
    pub fn rect(&self) -> [f64; 4] {
        let mut r = FS_RECTF { left: 0., top: 0., right: 0., bottom: 0. };
        // SAFETY: the annotation is open, `r` is a rectangle to write to.
        unsafe { self.page.api.FPDFAnnot_GetRect(self.raw, &mut r) };
        [r.left.min(r.right), r.bottom.min(r.top), r.left.max(r.right), r.bottom.max(r.top)].map(f64::from)
    }

    /// The corners of each piece of line, in the file's own order.
    pub fn quads(&self) -> Vec<[f64; 8]> {
        // SAFETY: the annotation is open.
        let count = unsafe { self.page.api.FPDFAnnot_CountAttachmentPoints(self.raw) };
        let quad = |i| {
            let mut q = FS_QUADPOINTSF { x1: 0., y1: 0., x2: 0., y2: 0., x3: 0., y3: 0., x4: 0., y4: 0. };
            // SAFETY: the annotation is open, `i` is below its count, `q` is a quad to write to.
            unsafe { self.page.api.FPDFAnnot_GetAttachmentPoints(self.raw, i, &mut q) };
            [q.x1, q.y1, q.x2, q.y2, q.x3, q.y3, q.x4, q.y4].map(f64::from)
        };
        (0..count).map(quad).collect()
    }

    /// Forgets the drawing the file gives for the annotation, in memory only: PDFium refuses to say the
    /// colour of an annotation that has one, and most readers write one.
    pub fn drop_appearance(&self) {
        for mode in 0..3 {
            // SAFETY: the annotation is open; a null text removes the entry.
            unsafe { self.page.api.FPDFAnnot_SetAP(self.raw, mode, ptr::null()) };
        }
    }

    /// The colour, once `drop_appearance` was called.
    pub fn color(&self) -> Option<[u8; 3]> {
        let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
        // SAFETY: the annotation is open, and the four numbers are there to write to. 0 is
        // FPDFANNOT_COLORTYPE_Color.
        let known = unsafe { self.page.api.FPDFAnnot_GetColor(self.raw, 0, &mut r, &mut g, &mut b, &mut a) } != 0;
        known.then_some([r, g, b].map(|v| v.min(255) as u8))
    }

    /// The place, in the page's list, of the annotation this one names under `key`.
    pub fn linked(&self, key: &str) -> Option<usize> {
        // SAFETY: the annotation is open; `keep` drops a null handle and closes the other.
        let other = self.page.keep(unsafe { self.page.api.FPDFAnnot_GetLinkedAnnot(self.raw, key) })?;
        // SAFETY: the page and the annotation are open.
        unsafe { self.page.api.FPDFPage_GetAnnotIndex(self.page.raw, other.raw) }.try_into().ok()
    }
}

impl Drop for Annotation<'_> {
    fn drop(&mut self) {
        // SAFETY: open until here.
        unsafe { self.page.api.FPDFPage_CloseAnnot(self.raw) }
    }
}
