#![allow(dead_code)]

use std::path::Path;

pub fn pdfium() -> bool {
    if std::env::var_os("STACKS_NO_PDFIUM").is_some_and(|v| v == "1") {
        eprintln!("not tested: STACKS_NO_PDFIUM=1");
        return false;
    }
    if let Some(path) = downloaded() {
        pdf::use_library(path);
    }
    if let Err(why @ pdf::PdfError::NoLibrary(_)) = pdf::info(b"") {
        panic!("{why}\nRun `cargo xtask pdfium` first, or set STACKS_NO_PDFIUM=1 to skip these tests.");
    }
    true
}

pub fn downloaded() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().unwrap();
    exe.ancestors().map(|dir| dir.join("pdfium").join(pdf::library_name())).find(|path| path.is_file())
}

pub const FIXTURES: [&str; 4] =
    ["mimic-macos-preview-yellow", "mimic-android-reader", "mimic-notes-colours-page-break", "extra-edge-cases"];

pub fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pdf/tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[derive(Clone)]
pub struct Text<'a> {
    pub x: f64,
    pub y: f64,
    pub size: f64,
    pub courier: bool,
    pub text: &'a str,
}

pub fn text(x: f64, y: f64, text: &str) -> Text<'_> {
    Text { x, y, size: 12., courier: false, text }
}

#[derive(Clone, Default)]
pub struct Annot<'a> {
    pub subtype: &'a str,
    pub rect: [f64; 4],
    pub quads: Vec<f64>,
    pub color: &'a [f64],
    pub contents: Option<&'a str>,
    pub reply_to: Option<usize>,
}

pub fn annot(subtype: &str, rect: [f64; 4]) -> Annot<'_> {
    Annot { subtype, rect, ..Annot::default() }
}

#[derive(Clone, Default)]
pub struct PageOf<'a> {
    pub text: Vec<Text<'a>>,
    pub annots: Vec<Annot<'a>>,
}

#[derive(Clone, Default)]
pub struct Options<'a> {
    pub roman: Option<usize>,
    pub info: &'a [(&'a str, &'a str)],
    pub trailer: &'a str,
}

pub fn line_quad(x1: f64, x2: f64, y: f64) -> Vec<f64> {
    tall_quad(x1, x2, y, 12.)
}

pub fn tall_quad(x1: f64, x2: f64, y: f64, size: f64) -> Vec<f64> {
    let (top, bottom) = (y + size * 0.8, y - size * 0.25);
    vec![x1, top, x2, top, x1, bottom, x2, bottom]
}

fn numbers(values: &[f64]) -> String {
    values.iter().map(f64::to_string).collect::<Vec<_>>().join(" ")
}

fn pdf_string(s: &str) -> String {
    if s.chars().all(|c| matches!(c, ' '..='~')) {
        return format!("({})", s.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)"));
    }
    let units: String = s.encode_utf16().map(|unit| format!("{unit:04X}")).collect();
    format!("<FEFF{units}>")
}

pub fn build_pdf(pages: &[PageOf], options: &Options) -> Vec<u8> {
    let mut objects = vec![String::new(), String::new()];
    for font in ["Helvetica", "Courier"] {
        objects.push(format!("<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"));
    }
    let mut kids = Vec::new();
    for page in pages {
        let draw = |t: &Text| {
            let font = if t.courier { "F2" } else { "F1" };
            format!("BT /{font} {} Tf {} {} Td {} Tj ET", t.size, t.x, t.y, pdf_string(t.text))
        };
        let stream = page.text.iter().map(draw).collect::<Vec<_>>().join("\n");
        objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
        let content = objects.len();
        let id = content + page.annots.len() + 1;
        for a in &page.annots {
            let mut body = format!("/Type /Annot /Subtype /{} /Rect [{}] /P {id} 0 R", a.subtype, numbers(&a.rect));
            if !a.quads.is_empty() {
                body += &format!(" /QuadPoints [{}]", numbers(&a.quads));
            }
            if !a.color.is_empty() {
                body += &format!(" /C [{}]", numbers(a.color));
            }
            if let Some(contents) = a.contents {
                body += &format!(" /Contents {}", pdf_string(contents));
            }
            if let Some(n) = a.reply_to {
                body += &format!(" /IRT {} 0 R", content + 1 + n);
            }
            objects.push(format!("<< {body} >>"));
        }
        let annots: String = (content + 1..id).map(|n| format!("{n} 0 R ")).collect();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> \
             /Contents {content} 0 R /Annots [{annots}] >>"
        ));
        kids.push(format!("{id} 0 R"));
    }
    let labels = options
        .roman
        .map_or(String::new(), |n| format!(" /PageLabels << /Nums [0 << /S /r >> {n} << /S /D /St 1 >>] >>"));
    objects[0] = format!("<< /Type /Catalog /Pages 2 0 R{labels} >>");
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len());
    let info: String = options.info.iter().map(|(k, v)| format!("/{k} {} ", pdf_string(v))).collect();
    objects.push(format!("<< {info}>>"));

    let mut out = "%PDF-1.7\n".to_string();
    let mut table = "0000000000 65535 f \n".to_string();
    for (i, body) in objects.iter().enumerate() {
        table += &format!("{:010} 00000 n \n", out.len());
        out += &format!("{} 0 obj\n{body}\nendobj\n", i + 1);
    }
    let (start, size) = (out.len(), objects.len());
    out += &format!("xref\n0 {}\n{table}trailer\n<< /Size {} /Root 1 0 R", size + 1, size + 1);
    out += &format!(" /Info {size} 0 R {} >>\nstartxref\n{start}\n%%EOF\n", options.trailer);
    out.into_bytes()
}
