//! Finds the links to other notes in a note's text, and points them somewhere else. Used to repoint
//! links when duplicate sources are merged. Wikilinks and Markdown links are found in the whole text,
//! properties included; links inside code are skipped.

pub(crate) mod code;
mod destination;

use std::ops::Range;

use crate::js::{decode_uri, encode_uri, re, trim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Wiki,
    Markdown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundLink {
    /// Where the whole link is in the text, in bytes: from `[[`, `[` or `!` to its closing bracket.
    pub start: usize,
    pub end: usize,
    pub original: String,
    pub kind: LinkKind,
    pub embed: bool,
    /// The path the link names, decoded, without its subpath.
    pub target: String,
    /// "#Heading", "#^block" or "".
    pub subpath: String,
    /// Of a wikilink: "|alias" or "". Of a Markdown link: the text in brackets.
    pub display: String,
}

/// A path and its subpath, the `#` with the second.
fn split_subpath(path: &str) -> (&str, &str) {
    path.split_at(path.find('#').unwrap_or(path.len()))
}

/// The links to notes and files of the vault, in order. Web addresses are left out.
pub fn find_links(text: &str) -> Vec<FoundLink> {
    let masked = code::mask(text);
    let mut out = wikilinks(text, &masked);
    let markdown = markdown_links(text, &masked, &out);
    out.extend(markdown);
    out.sort_by_key(|l| l.start);
    out
}

fn wikilinks(text: &str, masked: &str) -> Vec<FoundLink> {
    let mut out = Vec::new();
    for m in re!(r"(!?)\[\[([^\]\n]+?)\]\]").captures_iter(masked) {
        let (Some(whole), Some(inner)) = (m.get(0), m.get(2)) else { continue };
        // Masking keeps the place of every byte, and a match starts and ends on ASCII.
        let inner = &text[inner.range()];
        let bar = inner.find('|').unwrap_or(inner.len());
        // In a table the bar of an alias is escaped: `[[note\|alias]]`.
        let cut = if bar < inner.len() && inner[..bar].ends_with('\\') { bar - 1 } else { bar };
        let (path, display) = inner.split_at(cut);
        let (target, subpath) = split_subpath(path);
        out.push(FoundLink {
            start: whole.start(),
            end: whole.end(),
            original: text[whole.range()].to_string(),
            kind: LinkKind::Wiki,
            embed: !m[1].is_empty(),
            target: trim(target).to_string(),
            subpath: subpath.to_string(),
            display: display.to_string(),
        });
    }
    out
}

fn markdown_links(text: &str, masked: &str, wikilinks: &[FoundLink]) -> Vec<FoundLink> {
    let mut out = Vec::new();
    let mut last_end = 0;
    for m in re!(r"(!?)\[([^\]\n]*)\]\(").captures_iter(masked) {
        let (Some(open), Some(display)) = (m.get(0), m.get(2)) else { continue };
        let (mut start, mut display, mut embed) = (open.start(), display.range(), !m[1].is_empty());
        // In the alias of a wikilink, or in the title of the link before, it is not a link of its own.
        let before = wikilinks.partition_point(|w| w.start <= start);
        if start < last_end || before > 0 && start < wikilinks[before - 1].end {
            continue;
        }
        let Some((blanked, end)) = destination::read(masked, open.end()) else { continue };
        // Read again from the note itself, as the text below: a rewrite must not lose the code in it.
        let whole = destination::read(text, open.end()).filter(|(_, same)| *same == end);
        let dest = whole.map_or(blanked, |(dest, _)| dest);
        last_end = end;
        // An image that is itself a link, `[![cover](a.png)](note.md)`: the match began at the outer one.
        let outer = masked[end..].starts_with("](").then(|| destination::read(text, end + 2)).flatten();
        if let Some((dest, outer_end)) = outer.filter(|_| !embed && masked[display.clone()].starts_with("![")) {
            out.extend(markdown_link(text, start..outer_end, start + 1..end, false, dest));
            last_end = outer_end;
            (start, display, embed) = (start + 1, display.start + 2..display.end, true);
        }
        out.extend(markdown_link(text, start..end, display, embed, dest));
    }
    out
}

/// The link at a place of the text, when it is to a file of the vault.
fn markdown_link(text: &str, at: Range<usize>, display: Range<usize>, embed: bool, dest: String) -> Option<FoundLink> {
    if dest.is_empty() || re!(r"(?i)^[a-z][a-z0-9+.-]*:").is_match(&dest) {
        return None;
    }
    let decoded = decode_uri(&dest).unwrap_or(dest);
    let (target, subpath) = split_subpath(&decoded);
    (!target.is_empty()).then(|| FoundLink {
        start: at.start,
        end: at.end,
        original: text[at].to_string(),
        kind: LinkKind::Markdown,
        embed,
        target: target.to_string(),
        subpath: subpath.to_string(),
        display: text[display].to_string(),
    })
}

/// The link written for another path, with its subpath, its alias or text, and whether it embeds. A
/// Markdown link keeps an ending in ".md" if it had one.
pub fn retarget(link: &FoundLink, path: &str) -> String {
    let bang = if link.embed { "!" } else { "" };
    if link.kind == LinkKind::Wiki {
        return format!("{bang}[[{path}{}{}]]", link.subpath, link.display);
    }
    let is_md = |p: &str| p.to_ascii_lowercase().ends_with(".md");
    let extension = if is_md(&link.target) && !is_md(path) { ".md" } else { "" };
    let dest = encode_uri(&format!("{path}{extension}")).replace('(', "%28").replace(')', "%29");
    format!("{bang}[{}]({dest}{})", link.display, link.subpath.replace(' ', "%20"))
}

/// Points each link to the path `to` gives for it, and leaves the others. Gives the new text, and how many
/// links changed. An image inside the text of a link is a link too: both are changed.
pub fn relink(text: &str, to: impl Fn(&FoundLink) -> Option<String>) -> (String, usize) {
    relink_with(text, &to)
}

fn relink_with(text: &str, to: &dyn Fn(&FoundLink) -> Option<String>) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let (mut copied, mut count) = (0, 0);
    for mut link in find_links(text) {
        if link.start < copied {
            continue;
        }
        let Some(path) = to(&link) else { continue };
        if link.kind == LinkKind::Markdown && !link.embed {
            let (display, inside) = relink_with(&link.display, to);
            link.display = display;
            count += inside;
        }
        out.push_str(&text[copied..link.start]);
        out.push_str(&retarget(&link, &path));
        copied = link.end;
        count += 1;
    }
    out.push_str(&text[copied..]);
    (out, count)
}

/// `relink` with one path for every link `points` picks.
pub fn rewrite_links(text: &str, points: impl Fn(&FoundLink) -> bool, path: &str) -> (String, usize) {
    relink(text, |link| points(link).then(|| path.to_string()))
}
