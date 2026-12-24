//! What a note refers to: its links in every form, its pictures, its tags and its footnotes, read together from
//! the whole text. The index, the backlinks and `rewrite` (in `relink`) see the same links.

use std::{borrow::Cow, ops::Range};

use super::{
    destination::{self, Bracketed},
    front_matter,
    picture::{Size, alt_size, size},
    scan::{Found, What, scan, scan_line},
    wiki::WikiLink,
};

/// How a link is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkStyle {
    /// `[[target#anchor|alias]]`
    Wiki,
    /// `[text](target.md#anchor)`
    Markdown,
}

/// A link to a file of the vault, or to a place in the note itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference<'a> {
    /// The whole link in the text, with the `!` of an embed.
    pub range: Range<usize>,
    pub style: LinkStyle,
    pub embed: bool,
    /// In the front matter.
    pub property: bool,
    /// The file as it is named, `%20` read as a space; empty for a link inside the note.
    pub target: Cow<'a, str>,
    /// The heading or `^block` after `#`.
    pub anchor: Option<Cow<'a, str>>,
    /// The alias, or the text between the brackets of a Markdown link.
    pub shown: Option<&'a str>,
    /// Of an embed only.
    pub size: Option<Size>,
    /// What is between `[[` and `]]`, or the address of a Markdown link.
    pub(super) inner: Range<usize>,
}

/// A `[^label]`, or the `[^label]:` that starts its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footnote<'a> {
    pub range: Range<usize>,
    pub label: &'a str,
    pub definition: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading<'a> {
    pub references: Vec<Reference<'a>>,
    /// The tags of the text, `#` included. Those of the front matter are `front_tags`.
    pub tags: Vec<Range<usize>>,
    pub footnotes: Vec<Footnote<'a>>,
}

/// Reads a whole note, front matter included. Code, formulas and comments hold no link and no tag.
pub fn read(text: &str) -> Reading<'_> {
    let mark = if text.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
    let body = mark + front_matter(&text[mark..]);
    let mut reading = Reading::default();
    let mut at = mark;
    // A property holds wikilinks, as in Obsidian; the rest of YAML is its own language.
    for line in text[mark..body].split_inclusive('\n') {
        if line.contains("[[") {
            for found in scan_line(line).into_iter().filter(|found| found.what == What::Wiki) {
                reading.references.extend(reference(text, moved(found, at), true));
            }
        }
        at += line.len();
    }
    for found in scan(&text[body..]) {
        let found = moved(found, body);
        match found.what {
            What::Tag => reading.tags.push(found.at),
            What::Footnote { definition } => {
                let label = &text[found.at.start + 2..found.at.end - if definition { 2 } else { 1 }];
                reading.footnotes.push(Footnote { range: found.at, label, definition });
            }
            _ => reading.references.extend(reference(text, found, false)),
        }
    }
    reading
}

fn moved(found: Found, by: usize) -> Found {
    let what = match found.what {
        What::Link(parts) => What::Link(parts.moved(by)),
        What::Image(parts) => What::Image(parts.moved(by)),
        what => what,
    };
    Found { at: found.at.start + by..found.at.end + by, what }
}

pub(super) fn reference(text: &str, found: Found, property: bool) -> Option<Reference<'_>> {
    match found.what {
        What::Wiki => {
            let embed = text[..found.at.start].ends_with('!');
            let inner = found.at.start + 2..found.at.end - 2;
            let link = WikiLink::parse(&text[inner.clone()]);
            Some(Reference {
                range: found.at.start - usize::from(embed)..found.at.end,
                style: LinkStyle::Wiki,
                embed,
                property,
                target: link.target().into(),
                anchor: link.anchor().map(Cow::from),
                shown: link.alias,
                size: link.alias.filter(|_| embed).and_then(|alias| size(alias.rsplit('|').next()?)),
                inner,
            })
        }
        What::Link(parts) => markdown(text, found.at, parts, false),
        What::Image(parts) => markdown(text, found.at, parts, true),
        _ => None,
    }
}

fn markdown(text: &str, range: Range<usize>, parts: Bracketed, embed: bool) -> Option<Reference<'_>> {
    let address = &text[parts.address.clone()];
    if destination::is_outside(address) {
        return None;
    }
    let (target, anchor) = destination::decode(address);
    let shown = &text[parts.text];
    Some(Reference {
        range,
        style: LinkStyle::Markdown,
        embed,
        property: false,
        target,
        anchor,
        shown: Some(shown),
        size: embed.then(|| alt_size(shown)).flatten(),
        inner: parts.address,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The links as `target#anchor`, with `!` for an embed.
    fn links(text: &str) -> Vec<String> {
        let shown = |r: &Reference| {
            let anchor = r.anchor.as_ref().map(|a| format!("#{a}")).unwrap_or_default();
            format!("{}{}{anchor}", if r.embed { "!" } else { "" }, r.target)
        };
        read(text).references.iter().map(shown).collect()
    }

    fn tags(text: &str) -> Vec<&str> {
        read(text).tags.into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn every_form_of_link_is_read() {
        assert_eq!(
            links("[[Folder/Note]] [[Note.md]] [[#Part]] [[#^b1]]"),
            ["Folder/Note", "Note.md", "#Part", "#^b1"]
        );
        assert_eq!(links("| [[Note\\|alias]] | ![[p.png\\|300]] |"), ["Note", "!p.png"]);
        assert_eq!(
            links("[t](../folder/note.md#A%20part) [t](<with spaces.md>) [t](a%20b.md 'x') ![](i.png) [t](#here)"),
            ["../folder/note.md#A part", "with spaces.md", "a b.md", "!i.png", "#here"]
        );
        assert_eq!(links("[![x](i.png)](note.md)"), ["note.md", "!i.png"]);
        assert_eq!(links("[web](https://x.org) <https://x.org/[[a]]> [z](zotero://a) [m](mailto:a@b.c)"), [""; 0]);
        let text = "\u{feff}---\nup: \"[[A|b]]\"\n---\n[[B]]";
        let read = read(text);
        assert_eq!(
            read.references.iter().map(|r| (r.property, &*r.target)).collect::<Vec<_>>(),
            [(true, "A"), (false, "B")]
        );
        assert_eq!(&text[read.references[0].range.clone()], "[[A|b]]");
    }

    #[test]
    fn code_comments_and_formulas_hold_no_link_nor_tag() {
        for hidden in [
            "~~~\n[[a]] #b\n~~~",
            "````\n```\n[[a]] #b\n```\n[[a]]\n````",
            "> ```\n> [[a]] #b\n> ```",
            "`[[a]] #b` ``x ` [[a]] #b``",
            "two `lines\n[[a]] #b` of code",
            "%% [[a]] #b %%",
            "x %%[[a]] #b%% y",
            "%%\n[[a]]\n\n #b\n%%",
            "%%\n```\nx\n```\n#b\n%%",
            "<!-- [[a]] #b -->",
            "x <!-- [[a]]\n#b --> y",
            "<!--\n[[a]]\n\n#b\n-->",
            "$[[a]]$ $$ #b $$",
            "$$\n[[a]] #b\n\n#b\n$$",
            "\\[[a]] \\#b x#b",
        ] {
            assert!(
                links(hidden).is_empty() && tags(hidden).is_empty(),
                "{hidden:?} {:?} {:?}",
                links(hidden),
                tags(hidden)
            );
            // What follows is text again.
            let after = format!("{hidden}\n\n[[z]] #z");
            assert_eq!((links(&after), tags(&after)), (vec!["z".to_string()], vec!["#z"]), "{hidden:?}");
        }
    }

    #[test]
    fn what_is_not_closed_hides_nothing() {
        for text in [
            "%% [[a]] #b",
            "50%% [[a]]\n\n#b 60%%",
            "<!-- [[a]] #b",
            "$$ [[a]] #b",
            "$5 [[a]] #b $6",
            "` [[a]] #b",
            "`` [[a]] #b `",
            "a `b\n- [[a]] #b `c",
            "```\n[[a]] #b",
            "~~~\n[[a]] #b\n```",
            "%%\n[[a]] #b\n```\n%%\n```",
            "https://x.org/$a [[a]] #b $",
        ] {
            assert_eq!((links(text), tags(text)), (vec!["a".to_string()], vec!["#b"]), "{text:?}");
        }
        // Four spaces or more: text, as the rest of the app reads it.
        assert_eq!(links("    [[a]]"), ["a"]);
    }

    #[test]
    fn tags_start_a_word() {
        assert_eq!(
            tags("#a x #b/c (#no) x#no\n>#d\n> #e\n|#f|#g |\n# Title #h"),
            ["#a", "#b/c", "#d", "#e", "#f", "#g", "#h"]
        );
        assert_eq!(tags("---\nx: 1 #no\n---\n#yes #12"), ["#yes"]);
    }

    #[test]
    fn footnotes_are_neither_links_nor_tags() {
        let text = "A[^1] and [^long-one](x.md) [^#c].\n\n[^1]: See [[B]] #t\n  [^2]: x\ny [^2]: z [^a b]";
        let reading = read(text);
        let notes: Vec<_> = reading.footnotes.iter().map(|f| (f.label, f.definition)).collect();
        assert_eq!(notes, [("1", false), ("long-one", false), ("#c", false), ("1", true), ("2", true), ("2", false)]);
        assert_eq!(&text[reading.footnotes[3].range.clone()], "[^1]:");
        assert_eq!((links(text), tags(text)), (vec!["B".to_string()], vec!["#t"]));
    }
}
