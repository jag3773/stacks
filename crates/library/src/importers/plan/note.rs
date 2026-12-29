//! What an import needs to know of a reference note.

use logic::{
    front::{self, PropertyValue},
    path::VaultPath,
};

use crate::js::{is_space, re, trim};

/// The properties of a note, in order.
pub type Properties = Vec<(String, PropertyValue)>;

/// A reference note, read for an import.
#[derive(Clone, Debug, PartialEq)]
pub struct VaultNote {
    pub path: VaultPath,
    /// Its properties; the repaired ones when its block cannot be read.
    pub properties: Properties,
    /// Set when the block of properties is not valid YAML.
    pub repaired: Option<Repaired>,
    /// The first heading of its body.
    pub heading: Option<String>,
    /// The Zotero items its body links to, as "library/ABCD2345" or "groups/123/ABCD2345".
    pub zotero_items: Vec<String>,
    /// Its section of annotations holds highlights.
    pub annotated: bool,
}

/// The properties saved from a block that is not valid YAML.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repaired {
    pub properties: Properties,
    /// What goes between the `---` lines in place of the broken block.
    pub block: String,
    /// The lines that could not be kept. They are the user's: show them.
    pub lost: Vec<String>,
}

impl VaultNote {
    pub fn read(path: VaultPath, text: &str) -> VaultNote {
        let block = front::block(text);
        let body = match &block {
            // The body starts after the line that closes the block.
            Some(block) => text[block.end..].split_once('\n').map_or("", |(_, body)| body),
            None => text,
        };
        let broken = block.filter(|_| front::read_problem(text).is_some());
        let repaired = broken.map(|block| repair_properties(&text[block], body));
        VaultNote {
            path,
            properties: repaired.as_ref().map_or_else(|| front::properties(text), |r| r.properties.clone()),
            repaired,
            heading: first_heading(body).map(String::from),
            zotero_items: zotero_items(body),
            annotated: has_annotations(body),
        }
    }

    pub(super) fn property(&self, name: &str) -> Option<&PropertyValue> {
        self.properties.iter().find(|(key, _)| key == name).map(|(_, value)| value)
    }
}

fn first_heading(body: &str) -> Option<&str> {
    body.lines().find_map(|line| line.strip_prefix("# ").filter(|heading| !heading.is_empty()))
}

/// The Zotero items a text links to.
pub(super) fn zotero_items(text: &str) -> Vec<String> {
    let link = re!(r"zotero://select/(library|groups/\d+)/items/([A-Z0-9]{8})");
    link.captures_iter(text).map(|link| format!("{}/{}", &link[1], &link[2])).collect()
}

/// The "## Annotations" section of a note holds highlights: quoted passages, callouts or embedded images,
/// as Zotero Integration writes them. Plain text there, such as a note copied from Zotero ("Comment: 11
/// pages"), does not count.
pub fn has_annotations(body: &str) -> bool {
    let mut lines = body.split('\n').skip_while(|line| line.trim_end_matches(is_space) != "## Annotations");
    lines
        .by_ref()
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .any(|line| re!(r"^\s*>\s*\S|!\[\[").is_match(line))
}

/// Saves what it can of a block that is not valid YAML: every property that is valid by itself, as it is
/// written, with the comments, and the aliases, made again from the heading of the note. Aliases with quotes
/// that Zotero Integration did not escape are the usual case.
pub fn repair_properties(raw: &str, body: &str) -> Repaired {
    // Each with its property, or none for a comment.
    let mut kept: Vec<(Option<(String, PropertyValue)>, &str)> = Vec::new();
    let mut lost: Vec<&str> = Vec::new();
    let mut rest = raw;
    while !rest.is_empty() {
        // A property with the lines under it that belong to it: indented, or items of a list.
        let mut end = line_end(rest);
        let is_property = re!(r"^[^\s:#{\[][^:]*:").is_match(&rest[..end]);
        while is_property && end < rest.len() && re!(r"^(?:[ \t]|-\s|\r?\n)").is_match(&rest[end..]) {
            end += line_end(&rest[end..]);
        }
        let (piece, after) = rest.split_at(end);
        rest = after;
        if piece.starts_with('#') || trim(piece).is_empty() {
            kept.push((None, piece));
            continue;
        }
        let read = if is_property { front::properties(&fenced(piece)) } else { Vec::new() };
        let Ok([property]) = <[_; 1]>::try_from(read) else {
            lost.push(piece);
            continue;
        };
        // A key written twice, which YAML refuses, keeps its last value.
        let same_key =
            |(old, _): &(Option<(String, PropertyValue)>, _)| old.as_ref().is_some_and(|o| o.0 == property.0);
        match kept.iter_mut().find(|old| same_key(old)) {
            Some((old, text)) => {
                if old.as_ref() != Some(&property) {
                    lost.push(text);
                }
                (*old, *text) = (Some(property), piece);
            }
            None => kept.push((Some(property), piece)),
        }
    }
    let joined: String = kept
        .iter()
        .map(|(_, piece)| piece.strip_suffix('\n').unwrap_or(piece))
        .fold(String::new(), |joined, piece| joined + piece + "\n");
    let mut note = fenced(&joined);
    if let Some(heading) = first_heading(body).map(trim).filter(|h| !h.is_empty())
        && front::get_property(&note, "aliases").is_none_or(|aliases| aliases.is_empty())
    {
        note = front::set_property(&note, "aliases", &PropertyValue::List(vec![heading.to_string()]));
    }
    let lost = lost.iter().flat_map(|piece| piece.lines()).filter(|line| !trim(line).is_empty()).map(String::from);
    let block = front::block(&note).map(|block| note[block].to_string()).unwrap_or_default();
    Repaired { properties: front::properties(&note), block, lost: lost.collect() }
}

/// A note with this block of properties.
fn fenced(block: &str) -> String {
    let end = if block.is_empty() || block.ends_with('\n') { "" } else { "\n" };
    format!("---\n{block}{end}---\n")
}

/// The length of the first line, its end included.
fn line_end(text: &str) -> usize {
    text.find('\n').map_or(text.len(), |at| at + 1)
}
