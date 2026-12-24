//! Adds the highlights of a Kindle note to the reference of the same book.

use std::collections::HashSet;

use crate::js::{collapse_space, re, trim};

/// The Kindle plugin's block ID, at the end of the line that holds the highlight.
fn block_id(paragraph: &str) -> Option<&str> {
    Some(re!(r"(\^ref-[\w-]+)\s*(?:[\n\r\x{2028}\x{2029}]|$)").captures(paragraph)?.get(1)?.as_str())
}

/// A separator, such as the `---` the Kindle plugin puts between highlights.
fn is_rule(paragraph: &str) -> bool {
    re!(r"^[-*_\s]+$").is_match(paragraph)
}

/// The body of the reference with the Kindle note's highlights at its end: every paragraph it does not
/// have (one with the same `^ref-…` ID is had, even edited), under the heading of its section. The title
/// of the Kindle note is left out. `None` when there is nothing new.
pub fn add_kindle_highlights(reference: &str, kindle: &str) -> Option<String> {
    let had = paragraphs(reference);
    let ids: HashSet<&str> = had.iter().filter_map(|p| block_id(p)).collect();
    let mut have: HashSet<String> = had.iter().map(|p| collapse_space(p)).collect();
    let from = paragraphs(kindle);
    let mut added: Vec<&str> = Vec::new();
    let mut heading = None;
    for p in &from {
        if re!(r"^#{1,6}\s").is_match(p) && !p.contains('\n') {
            heading = (!re!(r"^#\s").is_match(p)).then_some(p.as_str());
            continue;
        }
        if is_rule(p) {
            // Kept with the highlights it separates, dropped when none of them is new.
            if added.last().is_some_and(|last| !is_rule(last)) {
                added.push(p);
            }
            continue;
        }
        if have.contains(&collapse_space(p)) || block_id(p).is_some_and(|id| ids.contains(id)) {
            continue;
        }
        added.extend(heading.take().filter(|h| !have.contains(&collapse_space(h))));
        added.push(p);
        have.insert(collapse_space(p));
    }
    while added.last().is_some_and(|last| is_rule(last)) {
        added.pop();
    }
    if added.is_empty() {
        return None;
    }
    let gap = match reference {
        "" => "",
        _ if reference.ends_with("\n\n") => "",
        _ if reference.ends_with('\n') => "\n",
        _ => "\n\n",
    };
    Some(format!("{reference}{gap}{}\n", added.join("\n\n")))
}

/// The blocks between empty lines. A fenced block of code is never cut: its empty lines and its `#` stay
/// inside it, and one left open runs to the end.
fn paragraphs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut flush = |lines: &mut Vec<&str>| {
        let first = lines.iter().position(|l| !trim(l).is_empty()).unwrap_or(lines.len());
        let block = lines.drain(..).skip(first).collect::<Vec<_>>().join("\n");
        let block = block.trim_end_matches(crate::js::is_space);
        if !block.is_empty() {
            out.push(block.to_string());
        }
    };
    for line in text.split('\n') {
        let mark = re!(r"^ {0,3}(`{3,}|~{3,})").captures(line).and_then(|m| m.get(1));
        match (fence, mark) {
            (Some(open), Some(mark)) => {
                let closes = mark.as_str().starts_with(open) && trim(&line[mark.end()..]).is_empty();
                fence = (!closes).then_some(open);
            }
            (Some(_), None) => {}
            (None, Some(mark)) => fence = Some(mark.as_str()),
            (None, None) if trim(line).is_empty() => {
                flush(&mut lines);
                continue;
            }
            _ => {}
        }
        lines.push(line);
    }
    flush(&mut lines);
    out
}
