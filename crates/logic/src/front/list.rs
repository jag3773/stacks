//! Editing a list in place: its style, its indentation, and the items that stay as they were written.

use super::{
    locate::{Entry, Item, line_end},
    write,
};

/// Where an item of the new list comes from.
#[derive(Clone, Copy)]
enum Origin {
    /// An item that was there: written as it was, with its quotes and its comment.
    Kept(usize),
    /// It takes the place of an item that goes, and keeps that one's comment.
    Replaces(usize),
    New,
}

/// `old` holds the empty items too, in the order they are written.
fn origins(old: &[String], new: &[String]) -> Vec<Origin> {
    let mut used = vec![false; old.len()];
    let mut origins = vec![Origin::New; new.len()];
    let mut next = 0;
    for (i, item) in new.iter().enumerate() {
        // From where the last one was found, then from the top: a list that did not move is matched in order.
        let mut order = (next..old.len()).chain(0..next);
        if let Some(at) = order.find(|&at| !used[at] && old[at] == *item) {
            used[at] = true;
            origins[i] = Origin::Kept(at);
            next = at + 1;
        }
    }
    for (i, origin) in origins.iter_mut().enumerate() {
        if matches!(origin, Origin::New) && used.get(i) == Some(&false) {
            used[i] = true;
            *origin = Origin::Replaces(i);
        }
    }
    origins
}

/// The numbers of a list written without quotes are joined by another one without quotes.
fn holds_numbers(yaml: &str, items: &[Item], old: &[String]) -> bool {
    let plain = |(item, text): (&Item, &String)| yaml[item.at.clone()] == **text && write::looks_like_number(text);
    !items.is_empty() && items.iter().zip(old).all(plain)
}

fn item_text(item: &str, flow: bool, quote: bool, numbers: bool) -> String {
    if numbers && !quote && write::looks_like_number(item) && !item.contains(',') {
        item.to_string()
    } else {
        write::text(item, flow, quote)
    }
}

/// The value `[a, b]` once it holds `new`: brackets, spacing, line breaks and comments are kept.
pub(super) fn flow(yaml: &str, entry: &Entry, items: &[Item], old: &[String], new: &[String], quote: bool) -> String {
    let numbers = holds_numbers(yaml, items, old);
    let write = |item: &str| item_text(item, true, quote, numbers);
    let (Some(first), Some(last)) = (items.first(), items.last()) else {
        return format!("[{}]", new.iter().map(|item| write(item)).collect::<Vec<_>>().join(", "));
    };
    if new.is_empty() {
        return "[]".to_string();
    }
    let between = |i: usize| match (items.get(i), items.get(i + 1)) {
        (Some(a), Some(b)) => &yaml[a.at.end..b.at.start],
        _ => ", ",
    };
    let usual = if between(0).trim() == "," { between(0) } else { ", " };
    let mut out = yaml[entry.value.start..first.at.start].to_string();
    let mut before: Option<usize> = None;
    for (i, (item, origin)) in new.iter().zip(origins(old, new)).enumerate() {
        let slot = match origin {
            Origin::Kept(at) | Origin::Replaces(at) => Some(at),
            Origin::New => None,
        };
        if i > 0 {
            let same = before.filter(|&at| slot == Some(at + 1));
            out.push_str(same.map_or(usual, between));
        }
        match origin {
            Origin::Kept(at) => out.push_str(&yaml[items[at].at.clone()]),
            _ => out.push_str(&write(item)),
        }
        before = slot;
    }
    out + &yaml[last.at.end..entry.value.end]
}

/// The lines of a list with dashes once it holds `new`, which is not empty. `None` when its dashes cannot
/// be told apart.
pub(super) fn dashes(
    yaml: &str,
    entry: &Entry,
    items: &[Item],
    old: &[String],
    new: &[String],
    quote: bool,
) -> Option<String> {
    let numbers = holds_numbers(yaml, items, old);
    let start = line_end(yaml, entry.colon);
    let mut lines = Vec::new();
    let mut at = start;
    for line in yaml.get(start..entry.lines.end)?.split_inclusive('\n') {
        lines.push((at, line));
        at += line.len();
    }
    let (head, first) = lines.iter().find(|(_, line)| !matches!(line.trim_start().chars().next(), None | Some('#')))?;
    let indent = &first[..first.len() - first.trim_start().len()];
    // The lines inside an item are further right than its dash.
    let is_dash = |line: &str| {
        let after = line.strip_prefix(indent).and_then(|rest| rest.strip_prefix('-'));
        after.is_some_and(|rest| rest.starts_with([' ', '\t', '\r', '\n']))
    };
    if lines.iter().filter(|(_, line)| is_dash(line)).count() != items.len() || old.len() != items.len() {
        return None;
    }
    let end = if first.ends_with("\r\n") { "\r\n" } else { "\n" };
    // The lines of an item, with the comments written above it. Those above the list stay whatever happens.
    let lines_of = |i: usize| {
        let from = if i == 0 { *head } else { line_end(yaml, items[i - 1].at.end) };
        from..line_end(yaml, items[i].at.end)
    };
    let mut out = yaml[start..*head].to_string();
    for (item, origin) in new.iter().zip(origins(old, new)) {
        let written = item_text(item, false, quote, numbers);
        match origin {
            Origin::Kept(i) => out.push_str(&yaml[lines_of(i)]),
            Origin::Replaces(i) if items[i].simple => {
                let (lines, value) = (lines_of(i), &items[i].at);
                out.push_str(&yaml[lines.start..value.start]);
                out.push_str(&written);
                out.push_str(&yaml[value.end..lines.end]);
            }
            _ => out.push_str(&format!("{indent}- {written}{end}")),
        }
    }
    Some(out)
}
