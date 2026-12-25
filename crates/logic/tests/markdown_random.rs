//! Notes made of random pieces of Markdown: reading never panics, what it finds is on the bounds of characters,
//! and a rewrite changes the links and nothing else.

use logic::markdown::{self as md, LinkStyle, Reading};

const PIECES: &[&str] = &[
    "a",
    "é",
    "日",
    "🦀",
    " ",
    "  ",
    "\n",
    "\n",
    "\n\n",
    "\r\n",
    "\r",
    "\t",
    "[[",
    "]]",
    "[",
    "]",
    "(",
    ")",
    "](",
    "![",
    "!",
    "|",
    "\\|",
    "\\",
    "#",
    "#t",
    " #é/b",
    "^",
    "[^1]",
    "[^1]: ",
    "`",
    "``",
    "```",
    "\n```\n",
    "\n````\n",
    "\n~~~\n",
    "~~~~",
    "$",
    "$$",
    "\n$$\n",
    "%%",
    "\n%%\n",
    "<!--",
    "-->",
    "<",
    ">",
    "> ",
    "\n>",
    "\n- ",
    "\n    ",
    "https://x.org/",
    "%20",
    "%",
    "%C3%A9",
    "[[a]]",
    "![[a.md#b|300]]",
    "[t](a.md)",
    "![x|9](<a b.png>)",
    "\"",
    "'",
    "\u{feff}",
    "---\n",
    "\n---\n",
    "tags: [a, b]\n",
    "k: \"[[a]]\"\n",
    "../",
    "/",
    "\u{200d}",
    "\u{fe0f}",
    "\u{301}",
    "\u{a0}",
];

/// A small generator with a fixed seed: the same notes at every run.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn note(&mut self) -> String {
        let front = if self.below(4) == 0 { "---\n" } else { "" };
        let pieces = (0..1 + self.below(24)).map(|_| PIECES[self.below(PIECES.len())]);
        format!("{front}{}", pieces.collect::<String>())
    }
}

/// Everything found is a piece of the text, in order and apart, a picture inside a link aside.
fn check(text: &str, reading: &Reading) {
    let mut end = 0;
    for link in &reading.references {
        let written = &text[link.range.clone()];
        assert!(written.starts_with(if link.embed { "!" } else { "[" }), "{text:?} {link:?}");
        assert!(written.ends_with(if link.style == LinkStyle::Wiki { "]]" } else { ")" }), "{text:?} {link:?}");
        assert!(link.range.start >= end || link.range.end <= end, "{text:?} {link:?}");
        end = end.max(link.range.end);
    }
    for tag in &reading.tags {
        assert!(text[tag.clone()].starts_with('#') && tag.len() > 1, "{text:?} {tag:?}");
    }
    for note in &reading.footnotes {
        assert!(text[note.range.clone()].starts_with("[^"), "{text:?} {note:?}");
    }
}

#[test]
fn random_notes_are_read_without_harm() {
    let mut random = Random(0x5eed);
    let mut found = 0;
    for _ in 0..60_000 {
        let text = random.note();
        let reading = md::read(&text);
        check(&text, &reading);
        found += reading.references.len();
        for line in text.split('\n') {
            for (range, _) in md::links(line) {
                assert!(!line[range].is_empty());
            }
            for image in md::images(line) {
                assert!(line[image.range].starts_with('!'));
            }
            if let Some(callout) = md::callout_parts(line) {
                let _ = (&line[callout.label], &line[callout.kind], &line[callout.title]);
            }
            for col in (0..=line.len()).filter(|at| line.is_char_boundary(*at)) {
                md::on_enter(line, col, false);
            }
            let (_, marker) = md::classify(line, false);
            let _ = (&line[marker..], md::flags(line, marker), md::web_link(line));
        }
        let mut lines = String::new();
        md::walk(&text).for_each(|line| lines.push_str(line.text));
        md::index(&text);
        md::aliases(&text);
    }
    assert!(found > 20_000, "{found} links");
}

#[test]
fn a_rewrite_changes_the_links_and_nothing_else() {
    let mut random = Random(0xb0a7);
    let (mut changed, mut left) = (0, 0);
    for _ in 0..60_000 {
        let text = random.note();
        assert_eq!(md::rewrite(&text, |_| None), (text.clone(), 0));
        assert_eq!(md::relink(&text, "No such note", "Other"), None);
        let new = "New (1) é";
        let hit = |target: &str| target == "a" || target == "a.md";
        let (out, count) = md::rewrite(&text, |link| {
            let anchor = link.anchor.as_ref().map(|a| a.to_string());
            hit(&link.target).then(|| (link.target.replacen('a', new, 1), anchor))
        });
        let (before, after) = (md::read(&text), md::read(&out));
        // The same links, in the same places, with their names changed.
        assert_eq!(before.references.len(), after.references.len(), "{text:?} gave {out:?}");
        assert_eq!((before.tags.len(), before.footnotes.len()), (after.tags.len(), after.footnotes.len()), "{text:?}");
        let (mut was, mut is, mut renamed) = (0, 0, 0);
        for (old, link) in before.references.iter().zip(&after.references) {
            assert_eq!(
                (&old.anchor, old.size, old.style),
                (&link.anchor, link.size, link.style),
                "{text:?} gave {out:?}"
            );
            if hit(&old.target) && link.target != old.target {
                assert_eq!(link.target, old.target.replacen('a', new, 1));
                renamed += 1;
            } else {
                assert_eq!(old.target, link.target, "{text:?} gave {out:?}");
            }
            if old.range.start >= was {
                assert_eq!(text[was..old.range.start], out[is..link.range.start], "{text:?} gave {out:?}");
                (was, is) = (old.range.end, link.range.end);
            }
        }
        assert_eq!(text[was..], out[is..]);
        assert_eq!(renamed, count, "{text:?} gave {out:?}");
        changed += count;
        left += usize::from(count == 0);
    }
    assert!(changed > 5_000 && left > 5_000, "{changed} changed, {left} notes left");
}

/// A long note of marks that nothing closes is read in one go: no mark looks at the whole rest again.
#[test]
fn marks_never_closed_cost_little() {
    let pieces = [
        "%%a ",
        "%% ",
        "<!-- ",
        "$a ",
        "$$ ",
        "$$a ",
        "[",
        "[[",
        "[a](",
        "[a](<",
        "![a](",
        "![",
        "`a ``b ```c ",
        "#",
        "\\",
        "%%\n",
        "<!--\n",
        "$$\n",
        "$$\n\n",
        "```\n~~~\n",
        "> ",
        "> ```\n",
        "- ```\n",
        "[[a|",
        "h",
        "https://",
        "[^",
        "](",
        "#a",
        "``\n",
        "[a]: ",
        "[[#",
        "![[a|",
    ];
    for piece in pieces {
        let text = piece.repeat(300_000 / piece.len());
        let time = || {
            let start = std::time::Instant::now();
            md::read(&text);
            md::walk(&text).count();
            start.elapsed()
        };
        // Well under a second in a debug build. A busy machine can double one try, not three in a row.
        let tries: Vec<_> = std::iter::repeat_with(time).take(3).take_while(|took| took.as_secs() >= 3).collect();
        assert!(tries.len() < 3, "{piece:?} took {tries:?}");
    }
}
