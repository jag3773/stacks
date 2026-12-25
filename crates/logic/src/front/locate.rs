//! Where each property is written: the bytes of its key, of its value and of the items of its list.
//!
//! The YAML parser says where things start and end. No line is guessed at, so a `#` or a `- ` inside a
//! text is never taken for a comment or an item.

use std::ops::Range;

use saphyr_parser::{BufferedInput, Event, Parser, ScalarStyle};

use super::read::unreadable;
use crate::lang::tr;

/// One key of the block. Every range is in bytes of the block.
pub(super) struct Entry {
    pub name: String,
    pub key: Range<usize>,
    /// Just after the colon.
    pub colon: usize,
    /// The value, its quotes or brackets included, without the comment that follows it.
    pub value: Range<usize>,
    pub shape: Shape,
    /// The lines of the entry, last line ending included. Empty lines and comments after it are not its own.
    pub lines: Range<usize>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Shape {
    /// Nothing after the colon but, perhaps, a comment.
    Empty,
    Plain,
    /// A text under `|` or `>`.
    Block,
    List {
        flow: bool,
        items: Vec<Item>,
    },
    Map {
        flow: bool,
    },
}

#[derive(Debug, PartialEq)]
pub(super) struct Item {
    pub at: Range<usize>,
    /// A value on its line, as opposed to a block text, a list or a map.
    pub simple: bool,
}

/// The end of the line that holds byte `at`, line ending included.
pub(super) fn line_end(text: &str, at: usize) -> usize {
    text[at..].find('\n').map_or(text.len(), |n| at + n + 1)
}

/// The start of the line that holds byte `at`.
pub(super) fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// The end of a value on its own. The parser counts the comment after a quoted text with the text, and the
/// empty lines after a block text with it.
fn scalar_end(yaml: &str, at: &Range<usize>, style: ScalarStyle) -> usize {
    let text = &yaml[at.clone()];
    let quote = match style {
        ScalarStyle::Plain => return at.end,
        ScalarStyle::Literal | ScalarStyle::Folded => {
            // The last line that is not blank keeps the spaces at its end: they are part of the text.
            let last = at.start + text.trim_end().len();
            return last + yaml[last..at.end].find(['\r', '\n']).unwrap_or(at.end - last);
        }
        ScalarStyle::SingleQuoted => '\'',
        ScalarStyle::DoubleQuoted => '"',
    };
    let Some(open) = text.find(quote) else { return at.end };
    let mut chars = text[open + 1..].char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '\\' && quote == '"' {
            chars.next();
        } else if c == quote {
            if quote == '\'' && chars.next_if(|(_, next)| *next == '\'').is_some() {
                continue;
            }
            return at.start + open + 1 + i + 1;
        }
    }
    at.end
}

/// Every key of the block, in order, or why the block cannot be edited line by line.
pub(super) fn entries(yaml: &str) -> Result<Vec<Entry>, String> {
    // The parser counts characters.
    let bytes: Vec<usize> = yaml.char_indices().map(|(i, _)| i).chain([yaml.len()]).collect();
    let byte = |chars: usize| bytes.get(chars).copied().unwrap_or(yaml.len());
    let no_key = || tr("the block holds no key", "le bloc ne contient aucune clé").to_string();

    let mut found: Vec<Entry> = Vec::new();
    // How many lists and maps are open. At 1, keys and values of the block take turns.
    let mut depth = 0;
    let mut key: Option<(String, Range<usize>)> = None;
    let mut started = false;
    let mut parser = Parser::new(BufferedInput::new(yaml.chars()));
    while let Some(event) = parser.next_event() {
        let (event, span) = event.map_err(|e| unreadable(&e))?;
        let at = byte(span.start.index())..byte(span.end.index()).max(byte(span.start.index()));
        let (shape, end) = match &event {
            Event::DocumentStart(_) if started => {
                return Err(tr("the block holds several documents", "le bloc contient plusieurs documents").into());
            }
            Event::DocumentStart(_) => {
                started = true;
                continue;
            }
            Event::Alias(_) => {
                return Err(tr(
                    "a value is shared between keys (`&name`, `*name`)",
                    "une valeur est partagée entre des clés (`&nom`, `*nom`)",
                )
                .into());
            }
            Event::SequenceEnd | Event::MappingEnd => {
                depth -= 1;
                // A bracket is the end of its list; a list with dashes ends with its last item.
                if let Some(entry) = found.last_mut().filter(|_| depth > 0 && !at.is_empty()) {
                    entry.reach(at.start + 1, depth);
                }
                continue;
            }
            Event::Scalar(text, style, ..) => {
                let shape = match style {
                    ScalarStyle::Literal | ScalarStyle::Folded => Shape::Block,
                    _ if text.is_empty() && at.is_empty() => Shape::Empty,
                    _ => Shape::Plain,
                };
                (shape, scalar_end(yaml, &at, *style))
            }
            Event::SequenceStart(..) => (Shape::List { flow: !at.is_empty(), items: Vec::new() }, at.end),
            Event::MappingStart(..) => (Shape::Map { flow: !at.is_empty() }, at.end),
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => continue,
        };
        let opens = matches!(shape, Shape::List { .. } | Shape::Map { .. });
        match (depth, key.take()) {
            (0, _) => match shape {
                Shape::Map { flow: false } => {}
                Shape::Map { flow: true } => {
                    return Err(tr(
                        "the keys are between braces, not one per line",
                        "les clés sont entre accolades, pas une par ligne",
                    )
                    .into());
                }
                Shape::Empty => {}
                _ => return Err(no_key()),
            },
            (1, None) => {
                let Event::Scalar(text, style, ..) = &event else {
                    return Err(tr("a key is not a text", "une clé n'est pas un texte").into());
                };
                let null = *style == ScalarStyle::Plain && matches!(&**text, "~" | "null" | "Null" | "NULL");
                key = Some((if null { String::new() } else { text.to_string() }, at.start..end));
            }
            (1, Some((name, key))) => {
                if found.iter().any(|entry| entry.name == name) {
                    return Err(format!(
                        "{} `{name}`",
                        tr("a key is written twice:", "une clé est écrite deux fois :")
                    ));
                }
                let first = line_start(yaml, key.start);
                let gap = yaml[key.end..].len() - yaml[key.end..].trim_start_matches([' ', '\t']).len();
                let colon = key.end + gap;
                if !yaml[first..key.start].bytes().all(|b| b == b' ') || !yaml[colon..].starts_with(':') {
                    return Err(format!(
                        "{} `{name}`",
                        tr("a key does not start its line:", "une clé ne commence pas sa ligne :")
                    ));
                }
                let colon = colon + 1;
                found.push(Entry { name, key, colon, value: at.start.max(colon)..colon, shape, lines: first..first });
                if let Some(entry) = found.last_mut() {
                    entry.reach(end, 1);
                }
            }
            _ => {
                if let Some(entry) = found.last_mut() {
                    if let (2, Shape::List { items, .. }) = (depth, &mut entry.shape) {
                        items.push(Item { at: at.start..end, simple: shape == Shape::Plain });
                    }
                    entry.reach(end, depth);
                }
            }
        }
        depth += usize::from(opens);
    }
    for entry in &mut found {
        entry.lines.end = line_end(yaml, entry.value.end);
    }
    Ok(found)
}

impl Entry {
    /// The value goes at least as far as `end`, and so does its last item when that is what was read.
    fn reach(&mut self, end: usize, depth: usize) {
        self.value.end = self.value.end.max(end);
        if let (true, Shape::List { items, .. }) = (depth > 1, &mut self.shape)
            && let Some(item) = items.last_mut()
        {
            item.at.end = item.at.end.max(end);
        }
    }

    /// The spaces before the key: those of every key of the block.
    pub fn indent<'a>(&self, yaml: &'a str) -> &'a str {
        &yaml[self.lines.start..self.key.start]
    }
}
