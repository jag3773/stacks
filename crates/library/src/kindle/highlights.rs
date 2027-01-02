use std::collections::HashSet;

use crate::{
    duplicates::{gap_after, paragraphs},
    js::{collapse_space, re},
};

fn block_id(paragraph: &str) -> Option<&str> {
    Some(re!(r"(\^ref-[\w-]+)\s*(?:[\n\r\x{2028}\x{2029}]|$)").captures(paragraph)?.get(1)?.as_str())
}

fn is_rule(paragraph: &str) -> bool {
    re!(r"^[-*_\s]+$").is_match(paragraph)
}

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
    Some(format!("{reference}{}{}\n", gap_after(reference), added.join("\n\n")))
}
