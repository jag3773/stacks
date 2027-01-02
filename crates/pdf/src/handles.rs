mod text_page;

use std::{ffi::c_ulong, marker::PhantomData, ptr};

use pdfium_render::prelude::*;

pub use text_page::{Char, TextPage};

use crate::PdfError;

type Api<'a> = &'a dyn PdfiumLibraryBindings;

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
    bytes: PhantomData<&'a [u8]>,
}

impl<'a> Document<'a> {
    pub fn open(api: Api<'a>, bytes: &'a [u8]) -> Result<Document<'a>, PdfError> {
        let raw = unsafe { api.FPDF_LoadMemDocument64(bytes, None) };
        if !raw.is_null() {
            return Ok(Document { api, raw, bytes: PhantomData });
        }
        match unsafe { api.FPDF_GetLastError() } {
            4 | 5 => Err(PdfError::Encrypted),
            _ => Err(PdfError::Corrupt),
        }
    }

    pub fn page_count(&self) -> usize {
        unsafe { self.api.FPDF_GetPageCount(self.raw) }.try_into().unwrap_or(0)
    }

    pub fn is_protected(&self) -> bool {
        unsafe { self.api.FPDF_GetSecurityHandlerRevision(self.raw) != -1 }
    }

    pub fn meta(&self, tag: &str) -> String {
        text(|to, size| unsafe { self.api.FPDF_GetMetaText(self.raw, tag, to.cast(), size) })
    }

    pub fn label(&self, page: usize) -> Option<String> {
        let label = text(|to, size| unsafe { self.api.FPDF_GetPageLabel(self.raw, page as i32, to.cast(), size) });
        Some(label).filter(|label| !label.is_empty())
    }

    pub fn page(&self, n: usize) -> Result<Page<'_>, PdfError> {
        let raw = unsafe { self.api.FPDF_LoadPage(self.raw, n as i32) };
        if raw.is_null() { Err(PdfError::Page(n + 1)) } else { Ok(Page { api: self.api, raw }) }
    }
}

impl Drop for Document<'_> {
    fn drop(&mut self) {
        unsafe { self.api.FPDF_CloseDocument(self.raw) }
    }
}

pub struct Page<'a> {
    api: Api<'a>,
    raw: FPDF_PAGE,
}

impl Page<'_> {
    pub fn view(&self) -> [f64; 4] {
        let mut r = FS_RECTF { left: 0., top: 0., right: 0., bottom: 0. };
        unsafe { self.api.FPDF_GetPageBoundingBox(self.raw, &mut r) };
        [r.left, r.bottom, r.right, r.top].map(f64::from)
    }

    pub fn annotation_count(&self) -> usize {
        unsafe { self.api.FPDFPage_GetAnnotCount(self.raw) }.try_into().unwrap_or(0)
    }

    pub fn annotation(&self, index: usize) -> Option<Annotation<'_>> {
        self.keep(unsafe { self.api.FPDFPage_GetAnnot(self.raw, index as i32) })
    }

    fn keep(&self, raw: FPDF_ANNOTATION) -> Option<Annotation<'_>> {
        (!raw.is_null()).then_some(Annotation { page: self, raw })
    }

    pub fn drawing_order(&self) -> Vec<usize> {
        const FORM: i32 = 5;
        let top = |i| unsafe { self.api.FPDFPage_GetObject(self.raw, i) };
        let count = unsafe { self.api.FPDFPage_CountObjects(self.raw) };
        let mut todo: Vec<FPDF_PAGEOBJECT> = (0..count).rev().map(top).collect();
        let mut out = Vec::new();
        while let Some(object) = todo.pop() {
            if object.is_null() {
                continue;
            }
            if unsafe { self.api.FPDFPageObj_GetType(object) } != FORM {
                out.push(object as usize);
                continue;
            }
            let count = unsafe { self.api.FPDFFormObj_CountObjects(object) };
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
        unsafe { self.api.FPDF_ClosePage(self.raw) }
    }
}

pub struct Annotation<'a> {
    page: &'a Page<'a>,
    raw: FPDF_ANNOTATION,
}

impl Annotation<'_> {
    pub fn subtype(&self) -> i32 {
        unsafe { self.page.api.FPDFAnnot_GetSubtype(self.raw) }
    }

    pub fn flags(&self) -> i32 {
        unsafe { self.page.api.FPDFAnnot_GetFlags(self.raw) }
    }

    pub fn has(&self, key: &str) -> bool {
        unsafe { self.page.api.FPDFAnnot_HasKey(self.raw, key) != 0 }
    }

    pub fn text(&self, key: &str) -> String {
        text(|to, size| unsafe { self.page.api.FPDFAnnot_GetStringValue(self.raw, key, to, size) })
    }

    pub fn rect(&self) -> [f64; 4] {
        let mut r = FS_RECTF { left: 0., top: 0., right: 0., bottom: 0. };
        unsafe { self.page.api.FPDFAnnot_GetRect(self.raw, &mut r) };
        [r.left.min(r.right), r.bottom.min(r.top), r.left.max(r.right), r.bottom.max(r.top)].map(f64::from)
    }

    pub fn quads(&self) -> Vec<[f64; 8]> {
        let count = unsafe { self.page.api.FPDFAnnot_CountAttachmentPoints(self.raw) };
        let quad = |i| {
            let mut q = FS_QUADPOINTSF { x1: 0., y1: 0., x2: 0., y2: 0., x3: 0., y3: 0., x4: 0., y4: 0. };
            unsafe { self.page.api.FPDFAnnot_GetAttachmentPoints(self.raw, i, &mut q) };
            [q.x1, q.y1, q.x2, q.y2, q.x3, q.y3, q.x4, q.y4].map(f64::from)
        };
        (0..count).map(quad).collect()
    }

    pub fn drop_appearance(&self) {
        for mode in 0..3 {
            unsafe { self.page.api.FPDFAnnot_SetAP(self.raw, mode, ptr::null()) };
        }
    }

    pub fn color(&self) -> Option<[u8; 3]> {
        let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
        let known = unsafe { self.page.api.FPDFAnnot_GetColor(self.raw, 0, &mut r, &mut g, &mut b, &mut a) } != 0;
        known.then_some([r, g, b].map(|v| v.min(255) as u8))
    }

    pub fn linked(&self, key: &str) -> Option<usize> {
        let other = self.page.keep(unsafe { self.page.api.FPDFAnnot_GetLinkedAnnot(self.raw, key) })?;
        unsafe { self.page.api.FPDFPage_GetAnnotIndex(self.page.raw, other.raw) }.try_into().ok()
    }
}

impl Drop for Annotation<'_> {
    fn drop(&mut self) {
        unsafe { self.page.api.FPDFPage_CloseAnnot(self.raw) }
    }
}
