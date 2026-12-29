//! The library's reader of links and the app's, `logic::markdown::read`, agree on notes made of every form
//! they share. Where they do not is named at the top of `links.rs`, and each difference is shown here.

use library::links::{LinkKind, find_links};
use logic::markdown::{LinkStyle, read};

type Link = (std::ops::Range<usize>, bool, bool, String, String);

/// The links to files, each as its place, whether it is a wikilink and an embed, its target and its anchor.
fn ours(text: &str) -> Vec<Link> {
    let links = find_links(text).into_iter();
    let links = links.filter(|l| !l.target.is_empty());
    links
        .map(|l| {
            let anchor = l.subpath.trim_start_matches('#').trim().to_string();
            (l.start..l.end, l.kind == LinkKind::Wiki, l.embed, l.target, anchor)
        })
        .collect()
}

fn theirs(text: &str) -> Vec<Link> {
    let links = read(text).references.into_iter().filter(|r| !r.target.is_empty());
    let mut links: Vec<Link> = links
        .map(|r| {
            let anchor = r.anchor.unwrap_or_default().trim().to_string();
            (r.range, r.style == LinkStyle::Wiki, r.embed, r.target.into_owned(), anchor)
        })
        .collect();
    links.sort_by_key(|l| l.0.start);
    links
}

const INLINE: &[&str] = &[
    "word",
    "été",
    "[[a]]",
    "[[F/b c]]",
    "![[p.png]]",
    "![[p.png|300]]",
    "[[ a # Part | shown ]]",
    "[[a#^b1|x [1] y]]",
    "[[a|x] y]]",
    "[[#here]]",
    "[[a [[b]]",
    "[t](n.md)",
    "[t](../F/n%20o.md#A%20part)",
    "[t](<my n (1).md> \"Title\")",
    "[t](n(1).md 'x')",
    "[t](a\\(b.md)",
    "[t](c%23d%2Ce.md)",
    "[t](#here)",
    "[`c` d](n.md)",
    "![](i.png)",
    "[![c](i%20j.png)](n.md#x)",
    "[web](https://x.org/a)",
    "[m](mailto:a@b.c)",
    "<https://x.org>",
    "`[[code]]`",
    "`` [[co`de]] ``",
    "`[t](n.md)`",
    "[ ]",
    "[x]",
    "[a](",
    "[[",
    "]]",
    "50%",
    "#tag",
    "*[[em]]*",
    "**[t](b.md)**",
    "==[[h]]==",
    "\"[[q]]\"",
    "([[r]])",
];

const FRONT: &[&str] = &[
    "",
    "---\ntitle: T\nup: \"[[A|b]]\"\n---\n",
    "\u{feff}---\r\nlist:\r\n  - \"[[A]]\"\r\n  - '[[F/b c#d]]'\r\n---\r\n",
];

/// Numbers that are the same at each run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.below(all.len())]
    }
}

fn note(dice: &mut Dice) -> String {
    let mut out = dice.of(FRONT).to_string();
    for _ in 0..1 + dice.below(6) {
        let inline: Vec<&str> = (0..1 + dice.below(6)).map(|_| dice.of(INLINE)).collect();
        let line = inline.join(dice.of(&[" ", " ", ", ", "; "]));
        out += &match dice.below(9) {
            0 => format!("# {line}\n\n"),
            1 => format!("- {line}\n  - {line}\n\n"),
            2 => format!("> {line}\n\n"),
            3 => format!("| a | {} |\n|---|---|\n| {} | b |\n\n", line.replace('|', "\\|"), line.replace('|', "\\|")),
            4 => format!("```rust\n{line}\n```\n\n"),
            5 => format!("~~~~\n```\n{line}\n~~~~\n{line}\n\n"),
            6 => format!("- [ ] {line}\r\n\r\n"),
            7 => format!("{line}\n{line}\n\n"),
            _ => format!("{line}\n\n"),
        };
    }
    out
}

#[test]
fn both_readers_find_the_same_links_in_generated_notes() {
    let mut dice = Dice(7);
    let mut found = 0;
    for _ in 0..20_000 {
        let text = note(&mut dice);
        let links = ours(&text);
        assert_eq!(links, theirs(&text), "{text}");
        found += links.len();
    }
    assert!(found > 20_000, "{found}");
}

/// Each form that only one of them reads, with what the library and the app find in it.
#[test]
fn they_differ_only_where_the_library_says_so() {
    let cases: &[(&str, &[&str], &[&str])] = &[
        ("[t](my note.md)", &["my note.md"], &[]),
        ("%% [[a]] %% <!-- [[b]] --> $[[c]]$", &["a", "b", "c"], &[]),
        ("---\nsee: \"[t](n.md)\"\n---\n", &["n.md"], &[]),
        ("\\[[a]] and \\[t](n.md)", &["a", "n.md"], &[]),
        ("[^1](n.md)", &["n.md"], &[]),
        ("```\n[[a]]", &[], &["a"]),
    ];
    let targets = |links: Vec<Link>| links.into_iter().map(|l| l.3).collect::<Vec<_>>();
    for (text, library, app) in cases {
        assert_eq!((targets(ours(text)), targets(theirs(text))), (texts(library), texts(app)), "{text:?}");
    }
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}
