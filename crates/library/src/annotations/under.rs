//! The text under a mark: the words of the page whose middle falls in its boxes.

use std::collections::HashMap;

use crate::{
    js::{collapse_space, is_space, re},
    pdf::{FontWidths, TextItem},
};

/// A box on the page, in points from the bottom left corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
}

/// One box for each piece of line, whatever the order of its corners; the whole rectangle without any.
pub fn boxes(quads: &[[f64; 8]], rect: [f64; 4]) -> Vec<Area> {
    let around = |xs: &[f64], ys: &[f64]| {
        let min = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let max = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        Area { left: min(xs), bottom: min(ys), right: max(xs), top: max(ys) }
    };
    if quads.is_empty() {
        return vec![around(&[rect[0], rect[2]], &[rect[1], rect[3]])];
    }
    quads.iter().map(|q| around(&[q[0], q[2], q[4], q[6]], &[q[1], q[3], q[5], q[7]])).collect()
}

/// The page's text under the boxes, in reading order.
pub fn text_under(items: &[TextItem], boxes: &[Area], widths: &FontWidths) -> String {
    let line = |area: &Area| {
        let parts = items.iter().map(|item| text_in(item, area, widths.get(&item.font)));
        parts.filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
    };
    join_lines(&boxes.iter().map(line).collect::<Vec<_>>())
}

/// A run of characters that are all spaces, or none.
struct Word {
    text: String,
    middle: f64,
    is_space: bool,
    /// In UTF-16 units, as JavaScript counts.
    length: f64,
}

/// The words of an item inside a box. Whole words: the box a reader draws rarely ends on the edge of a
/// letter.
fn text_in(item: &TextItem, area: &Area, widths: Option<&HashMap<char, f64>>) -> String {
    let [a, b, _, d, x, y] = item.transform;
    if b != 0. || a <= 0. {
        // Turned text is taken whole, or not at all.
        let inside =
            (area.left - 1.0..=area.right + 1.).contains(&x) && (area.bottom - 1.0..=area.top + 1.).contains(&y);
        return if inside { item.text.clone() } else { String::new() };
    }
    let height = [d.abs(), item.height].into_iter().find(|h| *h != 0.).unwrap_or(1.);
    let (top, bottom) = (y + height * 0.8, y - height * 0.2);
    let overlap = top.min(area.top) - bottom.max(area.bottom);
    if overlap < (top - bottom).min(area.top - area.bottom) * 0.5 {
        return String::new();
    }
    let words = words(item, x, widths);
    let inside = |w: &Word| !w.is_space && (area.left..=area.right).contains(&w.middle);
    match (words.iter().position(inside), words.iter().rposition(inside)) {
        (Some(first), Some(last)) => words[first..=last].iter().map(|w| w.text.as_str()).collect(),
        _ => String::new(),
    }
}

fn words(item: &TextItem, start: f64, widths: Option<&HashMap<char, f64>>) -> Vec<Word> {
    // The font's widths when it has all of them, otherwise a guess. Both are scaled to the width of the
    // whole item, so only their proportions count.
    let known = widths.filter(|widths| item.text.chars().all(|c| widths.contains_key(&c)));
    let width = |c: char| known.and_then(|widths| widths.get(&c).copied()).unwrap_or_else(|| usual_width(c));
    let total: f64 = item.text.chars().map(width).sum();
    let scale = item.width / if total == 0. { 1. } else { total };
    let mut at = start;
    let mut words: Vec<Word> = Vec::new();
    for c in item.text.chars() {
        let from = at;
        at += width(c) * scale;
        let middle = (from + at) / 2.;
        let (is_space, length) = (is_space(c), c.len_utf16() as f64);
        match words.last_mut() {
            // Chinese and Japanese have no spaces: each character is a word.
            Some(word) if word.is_space == is_space && !is_cjk(c) => {
                word.middle = (word.middle * word.length + middle) / (word.length + 1.);
                word.text.push(c);
                word.length += length;
            }
            _ => words.push(Word { text: c.to_string(), middle, is_space, length }),
        }
    }
    words
}

fn is_cjk(c: char) -> bool {
    ('\u{3000}'..='\u{9fff}').contains(&c)
}

/// About how wide a letter is, in font sizes, when the font does not say: Helvetica's proportions.
fn usual_width(c: char) -> f64 {
    match c {
        ' ' => 0.28,
        _ if "il.,;:'!|ìíîïĺļľłı".contains(c) => 0.25,
        _ if "jft()[]/\\r\"-".contains(c) => 0.35,
        'm' | 'w' | 'M' | 'W' => 0.85,
        'A'..='Z' => 0.68,
        '\u{3000}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{ff00}'..='\u{ffef}' => 1.,
        _ => 0.55,
    }
}

/// Lines of text as one, a word cut at the end of a line made whole ("hyphen-", "ation").
pub fn join_lines<S: AsRef<str>>(lines: &[S]) -> String {
    let mut out = String::new();
    for line in lines {
        let line = collapse_space(line.as_ref());
        if line.is_empty() {
            continue;
        }
        if re!(r"\p{Ll}-$").is_match(&out) && re!(r"^\p{Ll}").is_match(&line) {
            out.pop();
        } else if !out.is_empty() && !(out.ends_with(is_cjk) && line.starts_with(is_cjk)) {
            out.push(' ');
        }
        out.push_str(&line);
    }
    out
}
