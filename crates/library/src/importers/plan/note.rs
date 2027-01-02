use logic::{
    front::{self, PropertyValue},
    path::VaultPath,
};

use crate::js::{is_space, re, trim};

pub type Properties = Vec<(String, PropertyValue)>;

#[derive(Clone, Debug, PartialEq)]
pub struct VaultNote {
    pub path: VaultPath,
    pub properties: Properties,
    pub repaired: Option<Repaired>,
    pub heading: Option<String>,
    pub zotero_items: Vec<String>,
    pub annotated: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repaired {
    pub properties: Properties,
    pub block: String,
    pub lost: Vec<String>,
}

impl VaultNote {
    pub fn read(path: VaultPath, text: &str) -> VaultNote {
        let block = front::block(text);
        let body = match &block {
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

pub(super) fn zotero_items(text: &str) -> Vec<String> {
    let link = re!(r"zotero://select/(library|groups/\d+)/items/([A-Z0-9]{8})");
    link.captures_iter(text).map(|link| format!("{}/{}", &link[1], &link[2])).collect()
}

pub fn has_annotations(body: &str) -> bool {
    let mut lines = body.split('\n').skip_while(|line| line.trim_end_matches(is_space) != "## Annotations");
    lines
        .by_ref()
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .any(|line| re!(r"^\s*>\s*\S|!\[\[").is_match(line))
}

pub fn repair_properties(raw: &str, body: &str) -> Repaired {
    let mut kept: Vec<(Option<(String, PropertyValue)>, &str)> = Vec::new();
    let mut lost: Vec<&str> = Vec::new();
    let mut rest = raw;
    while !rest.is_empty() {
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

fn fenced(block: &str) -> String {
    let end = if block.is_empty() || block.ends_with('\n') { "" } else { "\n" };
    format!("---\n{block}{end}---\n")
}

fn line_end(text: &str) -> usize {
    text.find('\n').map_or(text.len(), |at| at + 1)
}
