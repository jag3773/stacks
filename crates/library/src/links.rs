//! Finds the links to other notes in a note's text, and points them somewhere else. Used to repoint
//! links when duplicate sources are merged. Wikilinks and Markdown links are found in the whole text,
//! properties included; links inside code are skipped.
//!
//! The app has a reader of links, `logic::markdown::read`, which finds what Obsidian follows. A merge needs
//! more: a link it does not see is left to a note that goes to the trash. So this one stays, and
//! also finds, where the app reads plain text:
//! - `[x](my note.md)`, an address with plain spaces, which the plugin supports;
//! - links in a comment (`%%`, `<!-- -->`) or between two `$`, which are links again once uncovered;
//! - Markdown links in the properties, links after a `\`, and a link whose text starts with `^`.
//!
//! And a block of code never closed runs to the end of the note here, while the app hides nothing for it.
//! `tests/links_agree.rs` holds both readers to the same answer on everything else.

pub(crate) mod code;
mod destination;

use std::ops::Range;

use crate::js::{decode_uri_component, encode_uri, re, trim};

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
    let mut at = 0;
    while let Some(start) = masked[at..].find("[[").map(|n| at + n) {
        // Brackets hidden in code are those of no link, but no name holds them either.
        let len = wiki_len(&masked[start + 2..]).filter(|len| wiki_len(&text[start + 2..]) == Some(*len));
        let Some(len) = len else {
            at = start + 1;
            continue;
        };
        at = start + len + 4;
        // Masking keeps the place of every byte, and a link starts and ends on ASCII.
        let inner = &text[start + 2..at - 2];
        let bar = inner.find('|').unwrap_or(inner.len());
        // In a table the bar of an alias is escaped: `[[note\|alias]]`.
        let cut = if bar < inner.len() && inner[..bar].ends_with('\\') { bar - 1 } else { bar };
        let (path, display) = inner.split_at(cut);
        let (target, subpath) = split_subpath(path);
        let embed = masked[..start].ends_with('!');
        let start = start - usize::from(embed);
        out.push(FoundLink {
            start,
            end: at,
            original: text[start..at].to_string(),
            kind: LinkKind::Wiki,
            embed,
            target: trim(target).to_string(),
            subpath: subpath.to_string(),
            display: display.to_string(),
        });
    }
    out
}

/// How long a wikilink is between its brackets. Its name holds none; its alias may, but not another link.
fn wiki_len(rest: &str) -> Option<usize> {
    let name = rest.find(['|', '[', ']', '\n'])?;
    let mut end = name;
    if rest[name..].starts_with('|') {
        loop {
            end += rest[end..].find(['[', ']', '\n'])?;
            match &rest.as_bytes()[end..] {
                [b']', b']', ..] => break,
                [b'[', b'[', ..] | [b'\n', ..] => return None,
                _ => end += 1,
            }
        }
    }
    (end > 0 && rest[end..].starts_with("]]")).then_some(end)
}

fn markdown_links(text: &str, masked: &str, wikilinks: &[FoundLink]) -> Vec<FoundLink> {
    let (mut out, mut wikilinks) = (Vec::new(), wikilinks.iter().peekable());
    // The brackets still open on the line: that of an image inside the text of a link closes first.
    let mut open: Vec<usize> = Vec::new();
    let mut at = 0;
    while let Some(next) = masked[at..].find(['[', ']', '\n', '\\']).map(|n| at + n) {
        at = next + 1;
        // In the alias of a wikilink, or in the address of the link before, there is no link of its own.
        while let Some(w) = wikilinks.next_if(|w| w.start <= next) {
            at = at.max(w.end);
        }
        if at > next + 1 {
            continue;
        }
        match masked.as_bytes()[next] {
            b'[' => open.push(next),
            b'\n' => open.clear(),
            b'\\' => at += usize::from(masked[at..].starts_with([']', '\\'])),
            _ => {
                let Some(start) = open.pop() else { continue };
                let inside = masked[at..].starts_with('(').then(|| destination::read(masked, at + 1));
                let Some((blanked, end)) = inside.flatten() else { continue };
                // Read again from the note itself, as the text below: a rewrite must not lose the code in it.
                let whole = destination::read(text, at + 1).filter(|(_, same)| *same == end);
                let dest = whole.map_or(blanked, |(dest, _)| dest);
                let embed = masked[..start].ends_with('!');
                out.extend(markdown_link(text, start - usize::from(embed)..end, start + 1..next, embed, dest));
                at = end;
            }
        }
    }
    out
}

/// The link at a place of the text, when it is to a file of the vault.
fn markdown_link(text: &str, at: Range<usize>, display: Range<usize>, embed: bool, dest: String) -> Option<FoundLink> {
    if dest.is_empty() || re!(r"(?i)^[a-z][a-z0-9+.-]*:").is_match(&dest) {
        return None;
    }
    // Cut first: a `%23` is a `#` of the name.
    let (target, subpath) = split_subpath(&dest);
    let decoded = |part: &str| decode_uri_component(part).unwrap_or_else(|| part.to_string());
    let (target, subpath) = (decoded(target), decoded(subpath));
    (!target.is_empty()).then(|| FoundLink {
        start: at.start,
        end: at.end,
        original: text[at].to_string(),
        kind: LinkKind::Markdown,
        embed,
        target,
        subpath,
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
    // Its escapes were read: written plain, a `)` would end the link.
    let escapes = [("%", "%25"), (" ", "%20"), ("(", "%28"), (")", "%29")];
    let subpath = escapes.iter().fold(link.subpath.clone(), |text, (c, escape)| text.replace(c, escape));
    format!("{bang}[{}]({dest}{subpath})", link.display)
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
