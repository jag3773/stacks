mod colors;
mod render;
mod section;
mod under;

use std::collections::{HashMap, HashSet};

pub use colors::{COLOR_NAMES, ColorMap, ColorRule, DEFAULT_COLOR_MAP, color_name, parse_color_map, rule_for};
pub use render::{RenderOptions, render_annotations};
pub use section::{END_MARKER, START_MARKER, apply_annotation_block, current_annotation_block, heading_level};
pub(crate) use section::{apply_block, section};
pub use under::join_lines;

use crate::{
    js::{self, trim},
    pdf::{AnnotatedPage, AnnotatedPdf, RawAnnotation},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AnnotationKind {
    Highlight,
    Underline,
    Strikeout,
    Squiggly,
    Note,
    Image,
}

impl AnnotationKind {
    fn of(subtype: &str) -> Option<AnnotationKind> {
        Some(match subtype {
            "Highlight" => AnnotationKind::Highlight,
            "Underline" => AnnotationKind::Underline,
            "StrikeOut" => AnnotationKind::Strikeout,
            "Squiggly" => AnnotationKind::Squiggly,
            "Text" | "FreeText" => AnnotationKind::Note,
            "Square" => AnnotationKind::Image,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            AnnotationKind::Highlight => "highlight",
            AnnotationKind::Underline => "underline",
            AnnotationKind::Strikeout => "strikeout",
            AnnotationKind::Squiggly => "squiggly",
            AnnotationKind::Note => "note",
            AnnotationKind::Image => "image",
        }
    }

    fn marks_text(self) -> bool {
        !matches!(self, AnnotationKind::Note | AnnotationKind::Image)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub id: String,
    pub kind: AnnotationKind,
    pub page: usize,
    pub page_label: String,
    pub color: Option<&'static str>,
    pub text: String,
    pub comments: Vec<String>,
    pub top: f64,
    pub left: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtractResult {
    pub annotations: Vec<Annotation>,
    pub page_count: usize,
    pub skipped: usize,
    pub pages_without_text: Vec<usize>,
}

pub fn collect_annotations(pdf: &AnnotatedPdf) -> ExtractResult {
    let mut out = ExtractResult { page_count: pdf.page_count, ..ExtractResult::default() };
    let mut ids = HashSet::new();
    for page in &pdf.pages {
        read_page(page, &mut ids, &mut out);
    }
    out.annotations.sort_by(|a, b| a.page.cmp(&b.page).then(b.top.total_cmp(&a.top)).then(a.left.total_cmp(&b.left)));
    out
}

fn read_page(page: &AnnotatedPage, ids: &mut HashSet<String>, out: &mut ExtractResult) {
    let raw: Vec<_> =
        page.annotations.iter().filter(|a| !matches!(a.subtype.as_str(), "Link" | "Widget" | "Popup")).collect();
    let mut own = Vec::new();
    for a in raw.iter().filter(|a| !is_reply(a)) {
        match AnnotationKind::of(&a.subtype) {
            Some(kind) => own.push((*a, kind)),
            None => out.skipped += 1,
        }
    }
    let (mut replies, orphans) = reply_threads(&raw, &own.iter().map(|(a, _)| a.index).collect());
    out.skipped += orphans;
    let has_text = page.items.iter().any(|i| !trim(&i.text).is_empty());
    let mut textless = false;
    for (a, kind) in own {
        let boxes = under::boxes(if kind.marks_text() { &a.quads } else { &[] }, a.rect);
        let text = if kind.marks_text() && has_text {
            under::text_under(&page.items, &boxes, &page.widths)
        } else {
            String::new()
        };
        let mut comments = vec![comment_of(a)];
        comments.extend(replies.remove(&a.index).unwrap_or_default());
        comments.retain(|c| !c.is_empty());
        if kind == AnnotationKind::Note && comments.is_empty() {
            continue;
        }
        textless |= kind != AnnotationKind::Note && !has_text;
        let label = page.label.as_deref().map(trim).filter(|l| !l.is_empty());
        out.annotations.push(Annotation {
            id: new_id(page.number, kind, &boxes, ids),
            kind,
            page: page.number,
            page_label: label.map_or_else(|| page.number.to_string(), str::to_string),
            color: a.color.map(color_name).or((kind == AnnotationKind::Highlight).then_some("yellow")),
            text,
            comments,
            top: boxes.iter().map(|b| b.top).fold(f64::NEG_INFINITY, f64::max),
            left: boxes.iter().map(|b| b.left).fold(f64::INFINITY, f64::min),
        });
    }
    if textless {
        out.pages_without_text.push(page.number);
    }
}

fn is_reply(a: &RawAnnotation) -> bool {
    a.in_reply_to.is_some() && matches!(a.subtype.as_str(), "Text" | "FreeText")
}

fn comment_of(a: &RawAnnotation) -> String {
    trim(&a.contents.replace("\r\n", "\n").replace('\r', "\n")).to_string()
}

fn reply_threads(raw: &[&RawAnnotation], kept: &HashSet<usize>) -> (HashMap<usize, Vec<String>>, usize) {
    let by_index: HashMap<usize, &RawAnnotation> = raw.iter().map(|a| (a.index, *a)).collect();
    let mut threads: HashMap<usize, Vec<String>> = HashMap::new();
    let mut orphans = 0;
    for a in raw.iter().filter(|a| is_reply(a)) {
        let comment = comment_of(a);
        if comment.is_empty() {
            continue;
        }
        let mut parent = a.in_reply_to;
        let mut visited = HashSet::from([a.index]);
        while let Some(p) = parent.filter(|p| !kept.contains(p)) {
            parent = by_index.get(&p).filter(|next| is_reply(next) && visited.insert(p)).and_then(|p| p.in_reply_to);
        }
        match parent {
            Some(p) => threads.entry(p).or_default().push(comment),
            None => orphans += 1,
        }
    }
    (threads, orphans)
}

fn new_id(page: usize, kind: AnnotationKind, boxes: &[under::Area], ids: &mut HashSet<String>) -> String {
    let round = |v: f64| js::number((v + 0.5).floor());
    let place = |b: &under::Area| [b.left, b.bottom, b.right, b.top].map(round).join(",");
    let place = format!("{page}|{}|{}", kind.as_str(), boxes.iter().map(place).collect::<Vec<_>>().join(";"));
    let mut id = short_hash(&place);
    let mut n = 1;
    while !ids.insert(id.clone()) {
        id = short_hash(&format!("{place}|{n}"));
        n += 1;
    }
    id
}

pub fn short_hash(s: &str) -> String {
    let mut hash = 0x811c_9dc5_u32;
    for unit in s.encode_utf16() {
        hash = (hash ^ u32::from(unit)).wrapping_mul(0x0100_0193);
    }
    let digit = |place: u32| char::from_digit(hash / 36u32.pow(place) % 36, 36);
    (0..6).rev().filter_map(digit).collect()
}
