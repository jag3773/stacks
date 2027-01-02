use std::collections::HashSet;

use logic::front;

use crate::{
    annotations::{END_MARKER, START_MARKER, apply_annotation_block, current_annotation_block},
    js::{collapse_space, is_space, re, trim},
    links::code::{closes_fence, fence_opened},
};

pub(crate) fn gap_after(text: &str) -> &'static str {
    match text {
        "" => "",
        t if t.ends_with("\n\n") || t.ends_with("\n\r\n") => "",
        t if t.ends_with('\n') => "\n",
        _ => "\n\n",
    }
}

pub fn split_note(text: &str) -> (&str, &str) {
    let Some(at) = front::block(text) else { return ("", text) };
    let end = text[at.end..].find('\n').map_or(text.len(), |line| at.end + line + 1);
    text.split_at(end)
}

pub fn paragraphs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut open = "";
    let mut flush = |lines: &mut Vec<&str>| {
        let paragraph = lines.join("\n");
        lines.clear();
        out.extend(Some(paragraph.trim_end_matches(is_space).to_string()).filter(|p| !p.is_empty()));
    };
    for line in text.split('\n') {
        if !open.is_empty() {
            if closes_fence(open, line) {
                open = "";
            }
        } else if let Some(mark) = fence_opened(line) {
            open = mark;
        } else if trim(line).is_empty() {
            flush(&mut lines);
            continue;
        }
        lines.push(line);
    }
    flush(&mut lines);
    out
}

fn is_heading(p: &str) -> bool {
    !p.contains('\n') && re!(r"^#{1,6}\s").is_match(p)
}

fn all_paragraphs(body: &str) -> Vec<String> {
    let body = body.trim_start_matches('\u{feff}');
    paragraphs(&body.replace(START_MARKER, "\n\n").replace(END_MARKER, "\n\n"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyMerge {
    pub body: String,
    pub annotations_copied: bool,
    pub paragraphs_added: usize,
}

pub fn merge_body(keep: &str, drop: &str, drop_name: &str, annotations_heading: &str) -> BodyMerge {
    let annotations = |text| current_annotation_block(text).unwrap_or_default();
    let theirs = annotations(drop);
    let annotations_copied = !theirs.is_empty() && annotations(keep).is_empty();
    let mut body =
        if annotations_copied { apply_annotation_block(keep, theirs, annotations_heading) } else { keep.to_string() };
    let mut have: HashSet<String> = all_paragraphs(&body).iter().map(|p| collapse_space(p)).collect();
    let mut added: Vec<String> = Vec::new();
    let mut paragraphs_added = 0;
    let mut heading: Option<String> = None;
    for p in all_paragraphs(drop) {
        if is_heading(&p) {
            let title = re!(r"^#\s").is_match(&p);
            heading = (!title).then(|| re!(r"^##\s+").replace(&p, "### ").into_owned());
        } else if have.insert(collapse_space(&p)) {
            added.extend(heading.take());
            added.push(p);
            paragraphs_added += 1;
        }
    }
    if !added.is_empty() {
        let mut new = format!("{}## Merged from {drop_name}\n\n{}\n", gap_after(&body), added.join("\n\n"));
        new = new.replace("\r\n", "\n");
        if keep.split_inclusive('\n').next().is_some_and(|line| line.ends_with("\r\n")) {
            new = new.replace('\n', "\r\n");
        }
        body += &new;
    }
    BodyMerge { body, annotations_copied, paragraphs_added }
}
