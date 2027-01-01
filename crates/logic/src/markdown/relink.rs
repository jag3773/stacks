use std::ops::Range;

use super::{
    destination::{decode, encode, split},
    refs::{LinkStyle, Reference, read},
    wiki::WikiLink,
};
use crate::note::{NoteKey, md_stem};

pub fn rewrite(text: &str, mut change: impl FnMut(&Reference) -> Option<(String, Option<String>)>) -> (String, usize) {
    let links = read(text).references;
    let mut edits = Vec::new();
    for (i, link) in links.iter().enumerate() {
        let Some((target, anchor)) = change(link) else { continue };
        if target == link.target && anchor.as_deref() == link.anchor.as_deref() {
            continue;
        }
        let new = match link.style {
            LinkStyle::Wiki => wiki(text, link, &target, anchor.as_deref()),
            LinkStyle::Markdown => markdown(text, link, &target, anchor.as_deref()),
        };
        edits.extend(new.map(|new| Edit { link: i, at: link.inner.clone(), new, target, anchor }));
    }
    edits.sort_by_key(|edit| edit.at.start);
    let mut out = apply(text, &edits);
    if !edits.is_empty() && !holds(&links, &edits, &out) {
        let mut kept: Vec<Edit> = Vec::new();
        for edit in edits.into_iter().take(100) {
            kept.push(edit);
            if !holds(&links, &kept, &apply(text, &kept)) {
                kept.pop();
            }
        }
        out = apply(text, &kept);
        edits = kept;
    }
    (out, edits.len())
}

struct Edit {
    link: usize,
    at: Range<usize>,
    new: String,
    target: String,
    anchor: Option<String>,
}

fn apply(text: &str, edits: &[Edit]) -> String {
    let (mut out, mut done) = (String::with_capacity(text.len()), 0);
    for edit in edits {
        out.push_str(&text[done..edit.at.start]);
        out.push_str(&edit.new);
        done = edit.at.end;
    }
    out.push_str(&text[done..]);
    out
}

fn holds(links: &[Reference], edits: &[Edit], out: &str) -> bool {
    let after = read(out).references;
    let mut wanted: Vec<(&str, Option<&str>)> = links.iter().map(|l| (&*l.target, l.anchor.as_deref())).collect();
    edits.iter().for_each(|edit| wanted[edit.link] = (&edit.target, edit.anchor.as_deref()));
    after.len() == links.len()
        && after.iter().zip(links).zip(wanted).all(|((new, old), wanted)| {
            let shown = new.shown == old.shown || old.shown.is_some_and(|shown| shown.contains("!["));
            (&*new.target, new.anchor.as_deref(), new.style) == (wanted.0, wanted.1, old.style) && shown
        })
}

fn wiki(text: &str, link: &Reference, target: &str, anchor: Option<&str>) -> Option<String> {
    let inner = &text[link.inner.clone()];
    let was = WikiLink::parse(inner);
    let anchor = if anchor == was.anchor() { was.anchor } else { anchor };
    let new = was.with(target, anchor);
    let read = WikiLink::parse(&new);
    let holds = read.target() == target && read.anchor == anchor && read.alias == was.alias;
    if !holds || new.contains(['\n', '\r']) || read.to.contains(['[', ']']) {
        return None;
    }
    let before = text[..link.range.start].rsplit('\n').next().unwrap_or_default();
    if link.property && !fits_yaml(target, before.contains(['"', '\''])) {
        return None;
    }
    Some(new)
}

fn fits_yaml(name: &str, quoted: bool) -> bool {
    let breaks = !quoted && [", ", ": ", " #", "{", "}"].iter().any(|mark| name.contains(mark));
    !name.contains(['"', '\'']) && !breaks
}

fn markdown(text: &str, link: &Reference, target: &str, anchor: Option<&str>) -> Option<String> {
    let inner = &text[link.inner.clone()];
    let angle = text[..link.inner.start].ends_with('<');
    let (path, was) = split(inner);
    let mut new = if target == link.target { path.to_string() } else { encode(target, inner, angle) };
    match (anchor, was) {
        (Some(anchor), Some(was)) if link.anchor.as_deref() == Some(anchor) => new = format!("{new}#{was}"),
        (Some(anchor), _) => new = format!("{new}#{}", encode(anchor, inner, angle)),
        (None, _) => {}
    }
    let (read, to) = decode(&new);
    (read == target && to.as_deref() == anchor).then_some(new)
}

pub fn relink(text: &str, old: &str, new: &str) -> Option<String> {
    let (whole, old) = (old.contains('/'), NoteKey::of(old));
    let (out, count) = rewrite(text, |link| {
        let folder = if whole { 0 } else { link.target.rfind('/').map_or(0, |slash| slash + 1) };
        let (folder, name) = link.target.split_at(folder);
        if link.property || name.is_empty() || NoteKey::of(name) != old {
            return None;
        }
        let extension = &name[md_stem(name).len()..];
        Some((format!("{folder}{new}{extension}"), link.anchor.as_ref().map(|a| a.to_string())))
    });
    (count > 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to(new: &str, text: &str) -> String {
        rewrite(text, |link| {
            let hit = md_stem(&link.target).ends_with('a');
            let anchor = link.anchor.as_ref().map(|a| a.to_string());
            hit.then(|| (link.target.replace('a', new), anchor))
        })
        .0
    }

    #[test]
    fn each_link_keeps_the_way_it_is_written() {
        assert_eq!(
            to("b c", "[[a]] ![[ a #x|y]] [[a.md]] [[f/a]] | [[a\\|y]] | ![[a|300]]"),
            "[[b c]] ![[ b c #x|y]] [[b c.md]] [[f/b c]] | [[b c\\|y]] | ![[b c|300]]"
        );
        assert_eq!(
            to("b c", "[a](a.md) [a](../f/a.md#x%20y 't') [a](<a.md>) ![a|9](a) [![](a)](a.md)"),
            "[a](b%20c.md) [a](../f/b%20c.md#x%20y 't') [a](<b c.md>) ![a|9](b%20c) [![](b%20c)](b%20c.md)"
        );
        let front = "\u{feff}---\r\nup: \"[[a]]\" # [a](a.md)\r\n---\r\n[[a]]\r\n\n[[a]]\n";
        assert_eq!(to("b", front), front.replace("[[a]]", "[[b]]"));
    }

    #[test]
    fn code_is_left_alone() {
        for text in
            ["`[[a]]`", "``[a](a.md) ` ``", "~~~\n[[a]]\n~~~\n", "````\n```\n[[a]]\n```\n````", "%%[[a]]%%", "$[[a]]$"]
        {
            assert_eq!(to("b", text), text);
        }
    }

    #[test]
    fn a_name_that_does_not_fit_is_not_written() {
        for (new, text) in [("x#y", "[[a]]"), ("x|y", "[[a]]"), ("x]", "[[a]]"), ("x\"y", "---\nup: \"[[a]]\"\n---\n")]
        {
            assert_eq!(to(new, text), text, "{new}");
        }
        assert_eq!(to("x$y", "$5 [[a]] [t](b/a.md)"), "$5 [[a]] [t](b/a.md)");
        assert_eq!(to("x$y", "[[a]] [[a]] [[a|b]]"), "[[x$y]] [[x$y]] [[x$y|b]]");
        assert_eq!(to("x, y", "---\nup: [[a]]\nq: \"[[a]]\"\n---\n"), "---\nup: [[a]]\nq: \"[[x, y]]\"\n---\n");
        assert_eq!(to("x#y (1", "[t](a.md)"), "[t](x%23y%20%281.md)");
    }

    #[test]
    fn a_renamed_note_is_followed_by_its_name() {
        let is = |text: &str, want: &str| assert_eq!(relink(text, "Old", "New").as_deref(), Some(want));
        is("[[old]] [[F/Old.md#x|y]] [t](../Old.md)", "[[New]] [[F/New.md#x|y]] [t](../New.md)");
        assert_eq!(relink("[[Older]] [[Old/x]] [[#Old]] `[[Old]]`", "Old", "New"), None);
        assert_eq!(relink("[[F/Old]] [[Old]]", "F/Old", "New").as_deref(), Some("[[New]] [[Old]]"));
        assert_eq!(relink("[[Cafe\u{301}]]", "Caf\u{e9}", "New").as_deref(), Some("[[New]]"));
    }
}
