use std::ops::Range;

use super::{markdown as md, note::NoteKey};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Anchor {
    Whole,
    Heading(String),
    Block(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    pub note: String,
    pub anchor: Anchor,
}

impl Target {
    pub fn label(&self) -> String {
        match &self.anchor {
            Anchor::Whole => self.note.clone(),
            Anchor::Heading(h) => format!("{} › {h}", self.note),
            Anchor::Block(id) => format!("{} › ^{id}", self.note),
        }
    }

    #[cfg(any(test, feature = "testing"))]
    pub fn written(&self) -> String {
        match &self.anchor {
            Anchor::Whole => self.note.clone(),
            Anchor::Heading(h) => format!("{}#{h}", self.note),
            Anchor::Block(id) => format!("{}#^{id}", self.note),
        }
    }
}

pub fn parse(line: &str) -> Option<Target> {
    let inner = line.trim().strip_prefix("![[")?.strip_suffix("]]")?;
    link_target(inner).filter(|target| !target.note.is_empty())
}

pub fn link_target(inner: &str) -> Option<Target> {
    if inner.contains(['[', ']']) {
        return None;
    }
    let link = md::WikiLink::parse(inner);
    let (note, anchor) = (link.target(), link.anchor().unwrap_or(""));
    if note.is_empty() && anchor.is_empty() {
        return None;
    }
    let anchor = match anchor.strip_prefix('^') {
        Some(id) if !id.is_empty() => Anchor::Block(id.to_string()),
        _ if anchor.is_empty() => Anchor::Whole,
        _ => Anchor::Heading(anchor.to_string()),
    };
    Some(Target { note: note.to_string(), anchor })
}

fn block_mark(line: &str) -> Option<Range<usize>> {
    let end = line.trim_end().len();
    let caret = line[..end].rfind('^')?;
    let id = &line[caret + 1..end];
    let alone = caret == 0 || line[..caret].ends_with([' ', '\t']);
    (alone && !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(caret..end)
}

fn lines(text: &str) -> Vec<(usize, &str)> {
    md::walk(text).filter(md::Line::outside).map(|l| (l.at, l.text)).collect()
}

pub fn block_ids(text: &str) -> Vec<&str> {
    lines(&text[md::front_matter(text)..])
        .into_iter()
        .filter_map(|(_, l)| block_mark(l).map(|r| &l[r.start + 1..r.end]))
        .collect()
}

fn find(text: &str, anchor: &Anchor) -> Option<Range<usize>> {
    let meta = md::front_matter(text);
    match anchor {
        Anchor::Whole => Some(meta..text.len()),
        Anchor::Heading(wanted) => {
            let heads = md::headings(text);
            let k = heads.iter().position(|(_, label, _)| {
                label.trim().eq_ignore_ascii_case(wanted.trim())
                    || label.trim().to_lowercase() == wanted.trim().to_lowercase()
            })?;
            let (level, _, start) = heads[k];
            let end = heads[k + 1..].iter().find(|(l, ..)| *l <= level).map_or(text.len(), |(.., at)| *at);
            Some(start..end)
        }
        Anchor::Block(id) => {
            let all = lines(&text[meta..]);
            let at = all.iter().position(|(_, l)| block_mark(l).is_some_and(|r| &l[r.start + 1..r.end] == id))?;
            let alone = block_mark(all[at].1).is_some_and(|r| all[at].1[..r.start].trim().is_empty());
            let last = if alone { at.checked_sub(1)? } else { at };
            let mut first = last;
            while first > 0
                && !all[first - 1].1.trim().is_empty()
                && all[first - 1].0 + all[first - 1].1.len() + 1 == all[first].0
            {
                first -= 1;
            }
            if all[last].1.trim().is_empty() {
                return None;
            }
            Some(meta + all[first].0..meta + all[at].0 + all[at].1.len())
        }
    }
}

pub fn section(text: &str, anchor: &Anchor) -> Option<String> {
    let range = find(text, anchor)?;
    let mut shown = text[range].trim_matches('\n').trim_end().to_string();
    if let Anchor::Block(_) = anchor {
        let last_start = shown.rfind('\n').map_or(0, |i| i + 1);
        if let Some(mark) = block_mark(&shown[last_start..]) {
            shown.truncate(last_start + mark.start);
            shown = shown.trim_end().to_string();
        }
    }
    (!shown.trim().is_empty()).then_some(shown)
}

pub fn excerpt(text: &str, anchor: &Anchor, lines: usize, bytes: usize) -> Option<String> {
    let whole = section(text, anchor)?;
    let mut shown = String::new();
    let (mut left, mut fence) = (lines, false);
    for line in whole.trim_start().lines() {
        if left == 0 || shown.len() >= bytes {
            shown.push_str(if fence { "```" } else { "…" });
            break;
        }
        let end = line.floor_char_boundary(bytes - shown.len());
        shown.push_str(&line[..end]);
        shown.push('\n');
        fence ^= line.trim_start().starts_with("```");
        left -= usize::from(!line.trim().is_empty());
    }
    Some(shown.trim_end().to_string())
}

pub fn position(text: &str, anchor: &Anchor) -> Option<usize> {
    find(text, anchor).map(|r| r.start)
}

pub fn renamed_heading(before: &str, after: &str) -> Option<(String, String)> {
    let (old, new) = (md::headings(before), md::headings(after));
    let changed: Vec<_> = old.iter().zip(&new).filter(|(a, b)| a.0 != b.0 || a.1 != b.1).collect();
    let [(was, now)] = changed.as_slice() else { return None };
    if old.len() != new.len() || was.0 != now.0 || now.1.trim().is_empty() || was.1.trim().is_empty() {
        return None;
    }
    Some((was.1.trim().to_string(), now.1.trim().to_string()))
}

pub fn rename_heading(text: &str, note: &str, old: &str, new: &str) -> (String, usize) {
    let note = NoteKey::of(note);
    md::rewrite(text, |link| {
        let hit = NoteKey::of(&link.target).may_mean(&note)
            && link.anchor.as_ref().is_some_and(|a| a.to_lowercase() == old.to_lowercase() && !a.starts_with('^'));
        hit.then(|| (link.target.to_string(), Some(new.to_string())))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(note: &str, anchor: Anchor) -> Option<Target> {
        Some(Target { note: note.into(), anchor })
    }

    #[test]
    fn a_preview_has_the_first_lines_only() {
        let text = "---\na: 1\n---\n# Title\n\none\n\ntwo\nthree\n\n## After\n\n```\nx\ny\n```\n";
        let of = |anchor: Anchor, lines| excerpt(text, &anchor, lines, 1000).unwrap();
        assert_eq!(of(Anchor::Whole, 3), "# Title\n\none\n\ntwo\n…");
        assert_eq!(of(Anchor::Heading("After".into()), 3), "## After\n\n```\nx\n```");
        assert_eq!(of(Anchor::Heading("After".into()), 9), "## After\n\n```\nx\ny\n```");
        assert_eq!(excerpt("ééééé", &Anchor::Whole, 3, 5).unwrap(), "éé");
        assert_eq!(excerpt("---\na: 1\n---\n", &Anchor::Whole, 3, 5), None);
        assert_eq!(excerpt(text, &Anchor::Heading("Absent".into()), 3, 5), None);
    }

    #[test]
    fn reads_an_embed_line() {
        assert_eq!(parse("![[Note]]"), target("Note", Anchor::Whole));
        assert_eq!(parse("  ![[Note#A title]]  "), target("Note", Anchor::Heading("A title".into())));
        assert_eq!(parse("![[ Note # A title | alias ]]"), target("Note", Anchor::Heading("A title".into())));
        assert_eq!(parse("![[Note#^abc-1]]"), target("Note", Anchor::Block("abc-1".into())));
        assert_eq!(parse("![[Note#^]]"), target("Note", Anchor::Heading("^".into())));
        assert_eq!(parse("![[Folder/Note]]"), target("Folder/Note", Anchor::Whole));
        for line in [
            "[[Note]]",
            "text ![[Note]]",
            "![[Note]] text",
            "![[]]",
            "![[#Title]]",
            "![[a]] ![[b]]",
            "![](a.png)",
            "",
            "![[a[b]]",
            "- ![[Note]]",
        ] {
            assert_eq!(parse(line), None, "{line:?}");
        }
        let t = parse("![[Note#Title]]").unwrap();
        assert_eq!((t.label(), t.written()), ("Note › Title".into(), "Note#Title".into()));
    }

    const NOTE: &str = "---\ntags: [a]\n---\n# Title\n\nIntro.\n\n## One\n\ntext one ^u1\n\n### Sub-one\n\nbelow.\n\n## Two\n\n```\n# not a title\n```\n\ntwo.\n\n# Other\n\nend ^end-1\n";

    #[test]
    fn shows_a_section() {
        let s = |a: Anchor| section(NOTE, &a);
        assert_eq!(s(Anchor::Heading("One".into())).unwrap(), "## One\n\ntext one ^u1\n\n### Sub-one\n\nbelow.");
        assert_eq!(s(Anchor::Heading("one".into())).unwrap(), s(Anchor::Heading(" ONE ".into())).unwrap());
        assert_eq!(s(Anchor::Heading("Sub-one".into())).unwrap(), "### Sub-one\n\nbelow.");
        assert_eq!(s(Anchor::Heading("Two".into())).unwrap(), "## Two\n\n```\n# not a title\n```\n\ntwo.");
        assert_eq!(s(Anchor::Heading("Title".into())).unwrap().lines().last(), Some("two."));
        assert_eq!(s(Anchor::Heading("Other".into())).unwrap(), "# Other\n\nend ^end-1");
        assert!(s(Anchor::Whole).unwrap().starts_with("# Title") && s(Anchor::Whole).unwrap().ends_with("end ^end-1"));
        assert_eq!(s(Anchor::Block("u1".into())).unwrap(), "text one");
        assert_eq!(s(Anchor::Block("end-1".into())).unwrap(), "end");
        for missing in
            [Anchor::Heading("Absent".into()), Anchor::Heading("not a title".into()), Anchor::Block("zzz".into())]
        {
            assert_eq!(s(missing), None);
        }
        assert_eq!(section("", &Anchor::Whole), None);
        assert_eq!(section("---\na: b\n---\n", &Anchor::Whole), None);
        assert_eq!(block_ids(NOTE), ["u1", "end-1"]);
        assert_eq!(position(NOTE, &Anchor::Heading("One".into())), Some(NOTE.find("## One").unwrap()));
        assert_eq!(position(NOTE, &Anchor::Whole), Some(NOTE.find("# Title").unwrap()));
    }

    #[test]
    fn finds_blocks() {
        let text = "a\nb ^x\nc\n\nlist\n- one\n- two\n^items\n\nend ^y";
        assert_eq!(section(text, &Anchor::Block("x".into())).unwrap(), "a\nb");
        assert_eq!(section(text, &Anchor::Block("items".into())).unwrap(), "list\n- one\n- two");
        assert_eq!(section(text, &Anchor::Block("y".into())).unwrap(), "end");
        for text in ["a^b", "a ^", "a ^b c", "^a\n", "x ^é"] {
            assert_eq!(section(text, &Anchor::Block("b".into())), None, "{text:?}");
        }
        assert_eq!(section("```\ncode ^x\n```\n", &Anchor::Block("x".into())), None);
        assert_eq!(block_ids("one ^a\n```\nx ^b\n```\n^c"), ["a", "c"]);
        assert_eq!(section("# É\r\n\r\ntext ^é1\r\n", &Anchor::Heading("é".into())).unwrap(), "# É\r\n\r\ntext ^é1");
    }

    #[test]
    fn rewrites_links_when_a_heading_is_renamed() {
        let (out, n) =
            rename_heading("![[N#One]] [[N#one|a]] [[N#Two]] [[M#One]] ![[N#^One]] [[N]]", "N", "One", "First");
        assert_eq!((out.as_str(), n), ("![[N#First]] [[N#First|a]] [[N#Two]] [[M#One]] ![[N#^One]] [[N]]", 2));
        assert_eq!(rename_heading("nothing", "N", "a", "b"), ("nothing".to_string(), 0));
        let text = "`[[N#One]]` ![[ N #One|x]]\n```\n![[N#One]]\n```\n";
        assert_eq!(
            rename_heading(text, "N", "One", "Z"),
            ("`[[N#One]]` ![[ N #Z|x]]\n```\n![[N#One]]\n```\n".to_string(), 1)
        );
    }
}
