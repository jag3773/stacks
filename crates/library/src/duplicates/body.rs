//! The text of two notes in one.

use std::collections::HashSet;

use logic::front;

use crate::{
    annotations::{END_MARKER, START_MARKER, apply_annotation_block, current_annotation_block},
    js::{collapse_space, is_space, re, trim},
};

/// What puts a blank line after a text.
fn gap_after(text: &str) -> &'static str {
    match text {
        "" => "",
        t if t.ends_with("\n\n") => "",
        t if t.ends_with('\n') => "\n",
        _ => "\n\n",
    }
}

/// A note as its properties, with the lines around them, and its body.
pub fn split_note(text: &str) -> (&str, &str) {
    let Some(at) = front::block(text) else { return ("", text) };
    let end = text[at.end..].find('\n').map_or(text.len(), |line| at.end + line + 1);
    text.split_at(end)
}

/// The blocks between blank lines. Code between fences is one block, with its blank lines and its `#`; a
/// fence left open runs to the end.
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
        let fence = re!(r"^ {0,3}(`{3,}|~{3,})(.*)").captures(line).and_then(|c| c.get(1));
        if !open.is_empty() {
            let closes = |f: &regex::Match| f.as_str().starts_with(open) && trim(&line[f.end()..]).is_empty();
            if fence.is_some_and(|f| closes(&f)) {
                open = "";
            }
        } else if let Some(fence) = fence {
            open = fence.as_str();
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

/// The paragraphs of a body, those of the annotations too. The markers never join the text beside them.
fn all_paragraphs(body: &str) -> Vec<String> {
    paragraphs(&body.replace(START_MARKER, "\n\n").replace(END_MARKER, "\n\n"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyMerge {
    pub body: String,
    /// The kept note had no annotations and took the other's.
    pub annotations_copied: bool,
    /// How many paragraphs were added at the end.
    pub paragraphs_added: usize,
}

/// The kept note's body with what only the other has: its annotations when the kept note has none, and at
/// the end every paragraph the kept note lacks, with the heading it was under. That is outside the
/// annotation markers, so extracting them again never removes it.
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
            // A heading of the first level is the title of the note, not of a part. The others go below
            // the "Merged from" one.
            let title = re!(r"^#\s").is_match(&p);
            heading = (!title).then(|| re!(r"^##\s+").replace(&p, "### ").into_owned());
        } else if have.insert(collapse_space(&p)) {
            added.extend(heading.take());
            added.push(p);
            paragraphs_added += 1;
        }
    }
    if !added.is_empty() {
        body = format!("{body}{}## Merged from {drop_name}\n\n{}\n", gap_after(&body), added.join("\n\n"));
    }
    BodyMerge { body, annotations_copied, paragraphs_added }
}
