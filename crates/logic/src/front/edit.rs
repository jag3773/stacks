//! Writing properties: the lines of one key change, every other byte of the note stays.
//!
//! A block that cannot be edited safely comes back unchanged, and `front_matter_problem` says why. Each edit
//! is also read back before it is returned: in the rare case where it would not give exactly what was asked,
//! the note comes back unchanged with no problem to report.

use super::{
    PropertyValue, block, list,
    locate::{Entry, Shape, entries, line_end},
    properties,
    read::{raw_items, read_problem},
    write,
};
use crate::lang::tr;

/// Why the note's properties cannot be edited safely; `None` when they can, or when there are none yet.
pub fn front_matter_problem(note: &str) -> Option<String> {
    let Some(at) = block(note) else {
        let first = after_mark(note).lines().next().unwrap_or_default();
        let unclosed =
            tr("The properties have no closing `---` line", "Les propriétés n'ont pas de ligne `---` pour les fermer");
        return (first.trim_end() == "---").then(|| unclosed.to_string());
    };
    let why = entries(&note[at]).err().or_else(|| read_problem(note))?;
    Some(format!("{} {why}", tr("The properties cannot be edited:", "Les propriétés ne peuvent pas être modifiées :")))
}

/// The note once `key` has this value. Its line keeps its place, its comment and the style of its list; a new
/// key goes at the end of the block, which is created if the note has none. Empty items of a list are left out.
pub fn set_property(note: &str, key: &str, value: &PropertyValue) -> String {
    let value = &match value {
        PropertyValue::List(items) => {
            PropertyValue::List(items.iter().filter(|item| !item.is_empty()).cloned().collect())
        }
        other => other.clone(),
    };
    if key.is_empty() || front_matter_problem(note).is_some() {
        return note.to_string();
    }
    let mut wanted = properties(note);
    match wanted.iter_mut().find(|(name, _)| name == key) {
        Some((_, old)) if same(old, value) => return note.to_string(),
        Some((_, old)) => *old = value.clone(),
        None => wanted.push((key.to_string(), value.clone())),
    }
    let Some(at) = block(note) else {
        let start = note.len() - after_mark(note).len();
        let end = line_ending(note);
        let tries = new_entry(key, value, "", end)
            .map(|entry| format!("{}---{end}{entry}---{end}{}", &note[..start], &note[start..]));
        return first_that_holds(note, tries, &wanted);
    };
    let yaml = &note[at.clone()];
    let Ok(found) = entries(yaml) else { return note.to_string() };
    let splice = |lines: std::ops::Range<usize>, new: String| {
        format!("{}{new}{}", &note[..at.start + lines.start], &note[at.start + lines.end..])
    };
    match found.iter().find(|entry| entry.name == key) {
        Some(entry) => {
            let old = raw_items(yaml, key);
            let tries = [Style::Usual, Style::OneLine, Style::Quoted];
            let tries =
                tries.map(|style| splice(entry.lines.clone(), rewrite(yaml, entry, old.as_deref(), value, style)));
            first_that_holds(note, tries, &wanted)
        }
        None => {
            let indent = found.first().map_or("", |entry| entry.indent(yaml));
            let tries = new_entry(key, value, indent, line_ending(note));
            first_that_holds(note, tries.map(|entry| splice(yaml.len()..yaml.len(), entry)), &wanted)
        }
    }
}

/// The note without `key`. The block goes with its last key, unless a comment is left in it.
pub fn remove_property(note: &str, key: &str) -> String {
    let Some((at, entry)) = find(note, key) else { return note.to_string() };
    let mut wanted = properties(note);
    wanted.retain(|(name, _)| name != key);
    let without = |end: usize| format!("{}{}", &note[..at.start + entry.lines.start], &note[end..]);
    let end = at.start + entry.lines.end;
    let left = without(end);
    let Some(rest) = block(&left).filter(|rest| left[rest.clone()].trim().is_empty()) else {
        // Below a text under `|+`, the empty lines and the indented comments left behind would join it: they go too.
        let inner = format!("{} ", entry.indent(&note[at.clone()]));
        let own = |line: &&str| line.trim().is_empty() || line.starts_with(&inner) && line.trim().starts_with('#');
        let own: usize = note[end..at.end].split_inclusive('\n').take_while(own).map(str::len).sum();
        return first_that_holds(note, [left, without(end + own)], &wanted);
    };
    let start = left.len() - after_mark(&left).len();
    let bare = format!("{}{}", &left[..start], &left[line_end(&left, rest.end)..]);
    // A body that starts with `---` would become a block itself: the empty one then stays.
    first_that_holds(note, [bare, left], &wanted)
}

/// The note once the key `from` is named `to`, its value untouched. Unchanged when `to` is already a key.
pub fn rename_property(note: &str, from: &str, to: &str) -> String {
    let Some((at, entry)) = find(note, from) else { return note.to_string() };
    let mut wanted = properties(note);
    if to.is_empty() || wanted.iter().any(|(name, _)| name == to) {
        return note.to_string();
    }
    if let Some((name, _)) = wanted.iter_mut().find(|(name, _)| name == from) {
        *name = to.to_string();
    }
    let (start, end) = (at.start + entry.key.start, at.start + entry.key.end);
    let tries =
        [false, true].map(|quote| format!("{}{}{}", &note[..start], write::text(to, false, quote), &note[end..]));
    first_that_holds(note, tries, &wanted)
}

/// Where the block is and where `key` is in it; `None` when it is missing or the block cannot be edited.
pub(super) fn find(note: &str, key: &str) -> Option<(std::ops::Range<usize>, Entry)> {
    if front_matter_problem(note).is_some() {
        return None;
    }
    let at = block(note)?;
    let entry = entries(&note[at.clone()]).ok()?.into_iter().find(|entry| entry.name == key)?;
    Some((at, entry))
}

/// The text without the byte-order mark some editors put first.
pub(super) fn after_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The line ending of the note's first line.
pub(super) fn line_ending(note: &str) -> &'static str {
    if note[..line_end(note, 0)].ends_with("\r\n") { "\r\n" } else { "\n" }
}

fn same(a: &PropertyValue, b: &PropertyValue) -> bool {
    a == b || matches!((a, b), (PropertyValue::Number(a), PropertyValue::Number(b)) if a.is_nan() && b.is_nan())
}

/// The first try whose properties are `wanted` and whose body is the note's; the note itself if none is.
pub(super) fn first_that_holds(
    note: &str,
    tries: impl IntoIterator<Item = String>,
    wanted: &[(String, PropertyValue)],
) -> String {
    let body = |text: &str| block(text).map_or(after_mark(text).len(), |at| text.len() - line_end(text, at.end));
    let holds = |new: &String| {
        let read = properties(new);
        front_matter_problem(new).is_none()
            && body(new) == body(note)
            && read.len() == wanted.len()
            && read.iter().zip(wanted).all(|(a, b)| a.0 == b.0 && same(&a.1, &b.1))
    };
    tries.into_iter().find(holds).unwrap_or_else(|| note.to_string())
}

/// The ways to write a value, tried in this order until one reads back.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// A text of several lines goes under `|`.
    Usual,
    OneLine,
    Quoted,
}

/// The lines of a key the block does not have yet.
fn new_entry(key: &str, value: &PropertyValue, indent: &str, end: &str) -> [String; 3] {
    [Style::Usual, Style::OneLine, Style::Quoted].map(|style| {
        let key = format!("{indent}{}:", write::text(key, false, style == Style::Quoted));
        key + &fresh_value(value, indent, " ", "", end, style)
    })
}

/// What follows the colon, whatever was there: the value, the comment of the line, and the lines below.
fn fresh_value(value: &PropertyValue, indent: &str, gap: &str, comment: &str, end: &str, style: Style) -> String {
    let inner = format!("{indent}  ");
    match value {
        PropertyValue::Null => format!("{comment}{end}"),
        PropertyValue::List(items) if items.is_empty() => format!("{gap}[]{comment}{end}"),
        PropertyValue::List(items) => {
            let line = |item: &String| format!("{inner}- {}{end}", write::text(item, false, style == Style::Quoted));
            format!("{comment}{end}{}", items.iter().map(line).collect::<String>())
        }
        PropertyValue::Text(text) if style == Style::Usual && text.contains('\n') => {
            match write::block(text, &inner, end) {
                Some((mark, lines)) => format!("{gap}{mark}{comment}{end}{lines}"),
                None => format!("{gap}{}{comment}{end}", write::quoted(text)),
            }
        }
        _ => format!("{gap}{}{comment}{end}", write::one_line(value, style == Style::Quoted)),
    }
}

/// The lines of a key once it has another value. `old` is what its list held.
fn rewrite(yaml: &str, entry: &Entry, old: Option<&[String]>, value: &PropertyValue, style: Style) -> String {
    let key_line = &yaml[entry.colon..line_end(yaml, entry.colon)];
    let end = if key_line.ends_with("\r\n") { "\r\n" } else { "\n" };
    let key_line = key_line.trim_end_matches(['\r', '\n']);
    let head = &yaml[entry.lines.start..entry.colon];
    let quote = style == Style::Quoted;

    let on_key_line = entry.value.start < entry.colon + key_line.len();
    let below = matches!(entry.shape, Shape::Block | Shape::List { flow: false, .. } | Shape::Map { flow: false });
    let after = yaml[entry.value.end..entry.lines.end].trim_end_matches(['\r', '\n']);
    let comment = if entry.shape == Shape::Empty || !on_key_line || below {
        // The value may still have one of its own, on a line below the key.
        comment_of(key_line).or_else(|| comment_of(after).filter(|_| !below)).unwrap_or_default()
    } else {
        after
    };
    let gap = match &yaml[entry.colon..entry.value.start] {
        gap if on_key_line && !gap.is_empty() && gap.trim().is_empty() => gap,
        _ => " ",
    };

    if let (PropertyValue::List(new), Shape::List { flow, items }, Some(old)) = (value, &entry.shape, old) {
        if *flow {
            // Left where it is, even when it starts below its key.
            let before = &yaml[entry.lines.start..entry.value.start];
            let after = &yaml[entry.value.end..entry.lines.end];
            return format!("{before}{}{after}", list::flow(yaml, entry, items, old, new, quote));
        }
        if !new.is_empty()
            && let Some(lines) = list::dashes(yaml, entry, items, old, new, quote)
        {
            return format!("{}{lines}", &yaml[entry.lines.start..line_end(yaml, entry.colon)]);
        }
    }
    let comment = if *value == PropertyValue::Null && comment.trim().is_empty() { "" } else { comment };
    format!("{head}{}", fresh_value(value, entry.indent(yaml), gap, comment, end, style))
}

/// The comment of a line that holds no text in quotes, with the spaces before it.
fn comment_of(line: &str) -> Option<&str> {
    let at = line.char_indices().find(|&(i, c)| c == '#' && line[..i].ends_with([' ', '\t']))?.0;
    Some(&line[line[..at].trim_end().len()..])
}
