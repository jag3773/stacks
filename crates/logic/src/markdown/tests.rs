#[test]
fn sets_a_front_matter_key() {
    let note = "---\nauthor: Herbert\ntags: [sf, novel]\nread:\n  - 2020\n  - 2023\n---\n# Dune\n\nauthor: not here\n";
    assert_eq!(
        set_front(note, "author", " Frank Herbert "),
        note.replacen("author: Herbert", "author: Frank Herbert", 1)
    );
    assert_eq!(set_front(note, "author", "Herbert"), note);
    assert_eq!(set_front(note, "tags", "sf,classic"), note.replace("[sf, novel]", "[sf, classic]"));
    assert_eq!(set_front(note, "read", "2024"), note.replace("  - 2020\n  - 2023\n", "  - 2024\n"));
    assert_eq!(set_front(note, "note", "9"), note.replace("---\n# Dune", "note: 9\n---\n# Dune"));
    assert_eq!(set_front("# Emma\n", "note", "10"), "---\nnote: 10\n---\n# Emma\n");
    assert_eq!(set_front("# Emma\n", "note", " "), "# Emma\n");
    assert_eq!(set_front(note, "read", ""), note.replace("read:\n  - 2020\n  - 2023\n", ""));
    assert_eq!(set_front("---\nnote: 9\n---\n# Emma\n", "note", ""), "# Emma\n");
    assert_eq!(set_front("---\r\nnote: 9\r\n---\r\n# Emma", "note", "8"), "---\r\nnote: 8\r\n---\r\n# Emma");

    let keys = ["Note".to_string(), "author".into(), "note".into()];
    let row = ["Dune".to_string(), "Herbert".into(), "9".into()];
    assert!(row_kept(&keys, &row, "") && row_kept(&keys, &row, "herb") && row_kept(&keys, &row, " Author: HER "));
    assert!(!row_kept(&keys, &row, "note:herb") && !row_kept(&keys, &row, "austen") && row_kept(&keys, &row, "note:9"));
}

use super::*;

#[test]
fn classifies_lines() {
    assert_eq!(classify("# Title", false), (Kind::Heading(1), 2));
    assert_eq!(classify("### T", false), (Kind::Heading(3), 4));
    assert_eq!(classify("#tag", false), (Kind::Para, 0));
    assert_eq!(classify("- a", false), (Kind::Bullet, 2));
    assert_eq!(classify("    * a", false), (Kind::Bullet, 6));
    assert_eq!(classify("- [ ] a", false), (Kind::Task(false), 6));
    assert_eq!(classify("- [x] a", false), (Kind::Task(true), 6));
    assert_eq!(classify("12. a", false), (Kind::Ordered, 4));
    assert_eq!(classify("> q", false), (Kind::Quote, 2));
    assert_eq!(classify("---", false), (Kind::Rule, 3));
    assert_eq!(classify("```rust", false), (Kind::Fence, 7));
    assert_eq!(classify("- a", true), (Kind::Code, 0));
    assert_eq!(classify("prose", false), (Kind::Para, 0));
}

#[test]
fn spots_mermaid_fences() {
    for yes in ["```mermaid", "```Mermaid", "  ```MERMAID", "``` mermaid", "```mermaid title"] {
        assert!(is_mermaid_fence(yes), "{yes:?}");
    }
    for no in ["```", "```rust", "```mermaids", "mermaid", "`mermaid`", ""] {
        assert!(!is_mermaid_fence(no), "{no:?}");
    }
}

#[test]
fn relinks_renamed_notes() {
    let text = "[[Test]] and [[test|alias]], [[ Test#title]] `[[Test]]`\n```\n[[Test]]\n```\n[[Test café]] [[Test]]";
    let want =
        "[[Trial]] and [[Trial|alias]], [[ Trial#title]] `[[Test]]`\n```\n[[Test]]\n```\n[[Test café]] [[Trial]]";
    assert_eq!(relink(text, "Test", "Trial").as_deref(), Some(want));
    assert_eq!(relink(text, "Other", "Trial"), None);
    assert_eq!(relink("```\n[[Test]]", "Test", "Trial").as_deref(), Some("```\n[[Trial]]"));
    let text = "![a](img/The%20cat.png \"t\") ![[the cat.png|300]] the cat.png";
    let want = "![a](img/A%20dog.png \"t\") ![[A dog.png|300]] the cat.png";
    assert_eq!(relink(text, "The cat.png", "A dog.png").as_deref(), Some(want));
    assert_eq!(index("![x](img/The%20cat.png)\n![[B.svg]]").1, ["the cat.png", "b.svg"]);
}

#[test]
fn styles_inline() {
    let line = "a **b** `c*` snake_case_x *é*";
    let mut f = vec![0u16; line.len()];
    inline(line, 0, &mut f);
    assert_eq!(f[2], DIM);
    assert_eq!(f[4], BOLD);
    assert_eq!(f[5], DIM | BOLD);
    assert_eq!(f[9], CODE);
    assert_eq!(f[10], CODE);
    assert!(f[13..25].iter().all(|&x| x == 0));
    assert_eq!(f[27], ITALIC);
    assert_eq!(f[28], ITALIC);
}

#[test]
fn styles_highlight_and_underline() {
    let on = |line: &str| flags(line, 0);
    let f = on("a ==b c== d");
    assert!(
        f[2..4].iter().all(|x| *x == DIM)
            && f[4..7].iter().all(|x| *x == HIGHLIGHT)
            && f[7..9].iter().all(|x| *x == DIM | HIGHLIGHT)
            && f[9] == 0
            && f[0] == 0
    );
    let f = on("a <u>b</u> c");
    assert!(
        f[2..5].iter().all(|x| *x == DIM) && f[5] == UNDER && f[6..10].iter().all(|x| *x == DIM | UNDER) && f[10] == 0
    );
    for line in [
        "a == b == c",
        "a ==b",
        "x==y==z",
        "====",
        "a === b ===",
        "<u>open",
        "closed é</u>",
        "base64 abc== or def== end",
        "?q==a&r==b",
    ] {
        assert!(on(line).iter().all(|x| x & (HIGHLIGHT | UNDER) == 0 && *x & DIM == 0), "{line}: {:?}", on(line));
    }
    let line = "==a== then {==fox==}{>>note<<} and ==b==";
    let f = on(line);
    assert!(
        f[2] == HIGHLIGHT && f[line.find("fox").unwrap()] == 0 && f[line.find("b==").unwrap()] == HIGHLIGHT,
        "{f:?}"
    );
    let f = on("==a {==fox==}{>>n<<}");
    assert!(f.iter().all(|x| x & HIGHLIGHT == 0), "an opener without a clean closer: {f:?}");
    assert!(on("`==a==` `<u>b</u>`").iter().all(|x| x & (HIGHLIGHT | UNDER) == 0));
    let f = on("**==a <u>é</u>==**");
    assert_eq!(f[4] & (BOLD | HIGHLIGHT), BOLD | HIGHLIGHT);
    assert_eq!(f[9] & (BOLD | HIGHLIGHT | UNDER), BOLD | HIGHLIGHT | UNDER);
}

#[test]
fn tags_are_found_outside_code() {
    let found =
        |line: &str, table: bool| tags(line, table).into_iter().map(|r| line[r].to_string()).collect::<Vec<_>>();
    assert_eq!(found("one #test and #a/b-c, #é", false), ["#test", "#a/b-c", "#é"]);
    assert_eq!(found("#alone", false), ["#alone"]);
    assert_eq!(found("`#code` and #true", false), ["#true"]);
    for none in ["", "#", "# title", "a#b", "#123", "##x", "empty `#a #b`"] {
        assert!(found(none, false).is_empty(), "{none}");
    }
    assert_eq!(found("| #a | b #c |", true), ["#a", "#c"]);
}

#[test]
fn highlights_in_color() {
    let on = |line: &str| flags(line, 0);
    for line in ["a <mark>b c</mark> d", "a <mark class=\"green\">b c</mark> d"] {
        let f = on(line);
        let at = line.find("b c").unwrap();
        assert!(
            f[at..at + 3].iter().all(|x| *x == HIGHLIGHT) && f[at - 1] == DIM && f[0] == 0 && *f.last().unwrap() == 0,
            "{line} {f:?}"
        );
    }
    for line in [
        "<mark class=\"scarlet\">x</mark>",
        "<mark>never closed",
        "</mark> alone",
        "<markdown>x</mark>",
        "<mark class=\"green>x</mark>",
    ] {
        assert!(on(line).iter().all(|x| x & HIGHLIGHT == 0), "{line}");
    }
    assert!(on("==a</mark> b==")[2..].iter().take(8).all(|x| x & HIGHLIGHT != 0));
    assert!(on("<mark>a== b</mark>").iter().skip(6).take(5).all(|x| x & HIGHLIGHT != 0));
    let line = "a ==b== <mark class=\"blue\">c</mark> <mark>d</mark> <mark class=\"purple\">é</mark>";
    let got: Vec<_> = highlights(line, false).into_iter().map(|(r, color)| (&line[r], color)).collect();
    assert_eq!(got, [("b", 0), ("c", 2), ("d", 0), ("é", 4)]);
    assert_eq!(mark_signs(0), ("==".to_string(), "=="));
    assert_eq!(mark_signs(3), ("<mark class=\"pink\">".to_string(), "</mark>"));
    assert_eq!(mark_signs(99).0, "<mark class=\"purple\">");
    for color in 0..MARKS.len() {
        let (open, close) = mark_signs(color);
        let line = format!("my {open}fox{close} here");
        let at = line.find("fox").unwrap();
        let cut = unmark(&line, &flags(&line, 0), at..at + 3, HIGHLIGHT);
        assert_eq!(cut, Some((3..at, at + 3..at + 3 + close.len())), "{line}");
        assert_eq!(highlights(&line, false), [(at..at + 3, color)], "{line}");
    }
}

#[test]
fn finds_the_highlighted_text() {
    fn found(line: &str, table: bool) -> Vec<&str> {
        highlights(line, table).into_iter().map(|(r, _)| &line[r]).collect()
    }
    assert_eq!(found("a ==b c== d ==e==", false), ["b c", "e"]);
    assert_eq!(found("- ==item== and", false), ["item"]);
    assert_eq!(found("==a **b** c== d", false), ["a **b** c"]);
    assert_eq!(found("**==a==**", false), ["a"]);
    assert_eq!(found("| ==Title== | other | ==é🙂== |", true), ["Title", "é🙂"]);
    for line in ["", "a b", "a == b", "abc== or def==", "{==fox==}{>>n<<}", "`==a==`", "==a"] {
        assert!(found(line, false).is_empty(), "{line}");
    }
}

#[test]
fn finds_the_marks_to_remove() {
    let cut = |line: &str, sel: Range<usize>, flag: u16| unmark(line, &flags(line, 0), sel, flag);
    assert_eq!(cut("a **bc** d", 5..5, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 4..4, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 6..6, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a ****", 4..4, BOLD), Some((2..4, 4..6)));
    assert_eq!(cut("a **bc** d", 0..0, BOLD), None);
    assert_eq!(cut("a **bc** d", 9..9, BOLD), None);
    assert_eq!(cut("a **bc** d", 8..8, BOLD), None);
    assert_eq!(cut("a **bc** d", 4..6, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 2..8, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 4..5, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 0..6, BOLD), None);
    assert_eq!(cut("a **bc** d", 4..10, BOLD), None);
    assert_eq!(cut("a **bc** d", 2..4, BOLD), None);
    assert_eq!(cut("~~x~~", 2..3, STRIKE), Some((0..2, 3..5)));
    assert_eq!(cut("==x==", 2..2, HIGHLIGHT), Some((0..2, 3..5)));
    assert_eq!(cut("<u>x</u>", 3..4, UNDER), Some((0..3, 4..8)));
    assert_eq!(cut("a `x` b", 3..3, CODE), Some((2..3, 4..5)));
    assert_eq!(cut("*x* or _y_", 1..1, ITALIC), Some((0..1, 2..3)));
    assert_eq!(cut("*x* or _y_", 8..8, ITALIC), Some((7..8, 9..10)));
    assert_eq!(cut("**x**", 2..3, ITALIC), None);
    assert_eq!(cut("**a *b* c**", 3..3, BOLD), Some((0..2, 9..11)));
    assert_eq!(cut("**a *b* c**", 5..5, BOLD), Some((0..2, 9..11)));
    assert_eq!(cut("**a *b* c**", 5..6, ITALIC), Some((4..5, 6..7)));
    assert_eq!(cut("<u>**é**</u>", 5..7, BOLD), Some((3..5, 7..9)));
    assert_eq!(cut("<u>**é**</u>", 5..7, UNDER), Some((0..3, 9..13)));
    let line = "日本 ==語 é🙂== end";
    let at = line.find("é").unwrap();
    assert_eq!(
        cut(line, at..at, HIGHLIGHT),
        Some((
            line.find("==").unwrap()..line.find("==").unwrap() + 2,
            line.rfind("==").unwrap()..line.rfind("==").unwrap() + 2
        ))
    );
    assert_eq!(cut("a **bc d", 5..5, BOLD), None);
    assert_eq!(cut("", 0..0, BOLD), None);
}

#[test]
fn colors_code() {
    let line = r#"let x = f("a // b", 42); // end"#;
    let mut f = vec![0u16; line.len()];
    code(line, "rust", &mut f);
    assert_eq!((f[0], f[4], f[8]), (KEYWORD, 0, 0));
    assert!(f[10..18].iter().all(|&x| x == STRING));
    assert_eq!((f[20], f[25]), (NUMBER, DIM | ITALIC | QUIET));
    let line = "fn f<'a>(x: &'a str) # '\\n'";
    let mut f = vec![0u16; line.len()];
    code(line, "rust", &mut f);
    assert!(f[3..21].iter().all(|&x| x == 0) && f[23] == STRING);
    code(line, "python", &mut f);
    assert_eq!(f[21], DIM | ITALIC | QUIET);
}

#[test]
fn finds_code_blocks() {
    let text = "a\n```rust\nmy\ncode\n```\nb\n```\nopened";
    assert_eq!(code_block(text, 10).map(|r| &text[r]), Some("my\ncode"));
    assert_eq!(code_block(text, 16).map(|r| &text[r]), Some("my\ncode"));
    assert_eq!((code_block(text, 0), code_block(text, 3), code_block(text, 30)), (None, None, None));
}

#[test]
fn finds_symbols_and_images() {
    let line = "a -> b != c `x -> y` <-> --> !== [[a->b]]";
    let mut f = vec![0u16; line.len()];
    inline(line, 0, &mut f);
    assert_eq!(symbols(line, 0, &f), vec![(2, 2, "→"), (7, 2, "≠"), (21, 3, "↔")]);
    let image = |line: &str| super::image(line).map(|image| (image.range, image.path));
    assert_eq!(image("look ![the cat](img/my%20cats.png \"title\") now"), Some((5..42, "img/my cats.png".into())));
    assert_eq!(image("![[photo.jpg|300]]"), Some((0..18, "photo.jpg".into())));
    assert_eq!((image("![]()"), image("[link](a.png)")), (None, None));
    assert_eq!(math("with $x^2$ and $y$"), Some((5..10, "x^2", false)));
    assert_eq!(math("$$ \\frac{1}{2} $$"), Some((0..17, "\\frac{1}{2}", true)));
    assert_eq!((math("$5 or $10"), math("5 $ or 10 $"), math("cost : 3$")), (None, None, None));
}

#[test]
fn continues_lists() {
    assert_eq!(on_enter("- a", 3, false), Enter::Insert("\n- ".into()));
    assert_eq!(on_enter("  9. a", 6, false), Enter::Insert("\n  10. ".into()));
    assert_eq!(on_enter("- [x] a", 7, false), Enter::Insert("\n- [ ] ".into()));
    assert_eq!(on_enter("> a", 3, false), Enter::Insert("\n> ".into()));
    assert_eq!(on_enter("- ", 2, false), Enter::Clear);
    assert_eq!(on_enter("  x", 3, false), Enter::Insert("\n  ".into()));
    assert_eq!(on_enter("- a", 3, true), Enter::Insert("\n".into()));
    assert_eq!(on_enter(">a", 2, false), Enter::Insert("\n>".into()));
    assert_eq!(on_enter("- a\r", 3, false), Enter::Insert("\r\n- ".into()));
    assert_eq!(on_enter("- \r", 2, false), Enter::Clear);
}

#[test]
fn opens_on_the_body() {
    let front = "---\ntags: [a]\n---\n";
    assert_eq!(body_start(&format!("{front}# Title\n\nStuff\n")), format!("{front}# Title\n\n").len());
    assert_eq!(body_start("# Title\nStuff"), "# Title\n".len());
    assert_eq!(body_start("# Title\n\n"), "# Title\n\n".len());
    assert_eq!(body_start("# Title"), "# Title".len());
    assert_eq!(body_start(""), 0);
    assert_eq!(body_start(&format!("{front}alone")), format!("{front}alone").len());
}

#[test]
fn a_quote_needs_no_space() {
    assert_eq!((classify(">a", false), classify("> a", false)), ((Kind::Quote, 1), (Kind::Quote, 2)));
    assert_eq!((classify(">", false), classify("  >>a", false)), ((Kind::Quote, 1), (Kind::Quote, 3)));
    assert_eq!(classify(">a", true).0, Kind::Code);
}

#[test]
fn a_callout_says_if_it_folds() {
    let read = |line: &str| {
        let c = callout_parts(line)?;
        Some((line[c.kind].to_string(), c.fold, line[c.title].to_string()))
    };
    let is = |line: &str, kind: &str, fold, title: &str| {
        assert_eq!(read(line), Some((kind.into(), fold, title.into())), "{line}");
    };
    is("> [!note]- A title ", "note", Fold::Closed, "A title");
    is(">[!Tip]+", "Tip", Fold::Open, "");
    is("> [!warning] É", "warning", Fold::Fixed, "É");
    is("> [!note|left]-é", "note", Fold::Closed, "é");
    assert_eq!((read("> [!note"), read("[!note]"), read("> x [!note]")), (None, None, None));
    assert_eq!(callout("> [!note]- x"), Some(2..9));
}

#[test]
fn reads_the_front_matter() {
    let block = "---\ntags: [a]\n# not a title\n---\n";
    let text = format!("{block}# Title\n[[Older]] #tag\n");
    assert_eq!(front_matter(&text), block.len());
    assert_eq!(front_matter("---\r\na: 1\r\n...\r\nafter"), "---\r\na: 1\r\n...\r\n".len());
    assert_eq!(front_matter("---\na: 1\n---"), "---\na: 1\n---".len());
    for plain in ["", "---", "---\na: 1\n", "\n---\na\n---\n", "# T\n---\na\n---\n", "----\na\n---\n"] {
        assert_eq!(front_matter(plain), 0, "{plain:?}");
    }
    assert_eq!(headings(&text), [(1, "Title", block.len())]);
    let linked = "---\nlook: \"[[Older]]\" #not\n---\n[[Older]] #yes\n".to_string();
    assert_eq!(index(&linked), (vec!["yes".to_string()], vec!["older".to_string()]));
    assert_eq!(relink(&linked, "older", "Newer").unwrap(), "---\nlook: \"[[Older]]\" #not\n---\n[[Newer]] #yes\n");
    assert_eq!(relink("---\nlook: \"[[Older]]\"\n---\nnothing\n", "older", "Newer"), None);
    let inline =
        "---\ntags: [project, \"#café\", project]\naliases: Stacks app, 'Stacks'\ntagsx: [not]\n---\n#body #project\n";
    assert_eq!(index(inline).0, ["project", "café", "body"]);
    assert_eq!(aliases(inline), ["Stacks app", "Stacks"]);
    let dashes = "---\naliases:\n  - \"One name\"\n  - Other\ntags:\n- a\n---\n";
    assert_eq!(
        (aliases(dashes), index(dashes).0),
        (vec!["One name".to_string(), "Other".to_string()], vec!["a".to_string()])
    );
    assert!(aliases("aliases: [outside the block]\n").is_empty() && aliases("---\naliases:\n---\n").is_empty());
}

#[test]
fn lists_headings() {
    let text = "# One\nprose #not\n\n### Three ##\n```\n# code\n```\n| # | t |\n#tight\n## Two\n```\n# after a block never closed\n";
    let third = text.find("###").unwrap();
    assert_eq!(
        headings(text),
        [
            (1, "One", 0),
            (3, "Three ##", third),
            (2, "Two", text.find("## Two").unwrap()),
            (1, "after a block never closed", text.rfind("# ").unwrap())
        ]
    );
    assert!(headings("```\n# a\n```\n```\n# b\n```").is_empty());
}

#[test]
fn fills_a_template() {
    let at = |t: &str| fill(t, "Plan", "2026-10-13", "09:05");
    assert_eq!(at("# {{title}}\n{{date}} {{time}}\n"), ("# Plan\n2026-10-13 09:05\n".to_string(), 24));
    assert_eq!(at("a {{cursor}}b {{cursor}}c"), ("a b c".to_string(), 2));
    assert_eq!(at("end"), ("end".to_string(), 3));
    assert_eq!(at("{{ Title }}|{{DATE}}|{{ time }}").0, "Plan|2026-10-13|09:05");
    assert_eq!(at("{{unknown}} and {{title").0, "{{unknown}} and {{title");
    assert_eq!(at("{{}} {{ }}").0, "{{}} {{ }}");
    assert_eq!(fill("{{title}}", "{{date}} é😀", "d", "t"), ("{{date}} é😀".to_string(), "{{date}} é😀".len()));
    assert_eq!(fill("é {{cursor}}😀 {{title}}", "日本", "", ""), ("é 😀 日本".to_string(), "é ".len()));
    assert_eq!(at(""), (String::new(), 0));
    assert_eq!(at("{{{title}}}").0, "{{{title}}}");
    assert_eq!(at("{{title}}{{title}}").0, "PlanPlan");
}

#[test]
fn makes_a_template_of_a_note() {
    assert_eq!(templatize("# Meeting\n\nPoints to cover\n"), "# {{title}}\n\nPoints to cover\n");
    assert_eq!(templatize("prose"), "# {{title}}\n\nprose");
    assert_eq!(templatize("---\ntags: [a]\n---\n# Who\nafter"), "---\ntags: [a]\n---\n# {{title}}\nafter");
    assert_eq!(templatize("---\ntags: [a]\n---\nprose"), "---\ntags: [a]\n---\n# {{title}}\n\nprose");
    assert_eq!(templatize("```\n# code\n```\n"), "# {{title}}\n\n```\n# code\n```\n");
    assert_eq!(templatize(""), "# {{title}}\n\n");
    assert_eq!(templatize("## Two\n# One"), "## Two\n# {{title}}");
    assert_eq!(fill(&templatize("# Meeting\nx"), "Monday", "", "").0, "# Monday\nx");
}

#[test]
fn restyles_lines_into_lists() {
    let to = |block: &str, style| restyle(block, style).0;
    assert_eq!(to("a\nb", ListStyle::Bullet), "- a\n- b");
    assert_eq!(to("- a\n  - b\n  - c\n- d", ListStyle::Ordered), "1. a\n  1. b\n  2. c\n2. d");
    assert_eq!(to("1. a\n   2. b", ListStyle::Bullet), "- a\n   - b");
    assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Ordered), "1. a\n2. b");
    assert_eq!(to("- a\n- [x] b", ListStyle::Task), "- [ ] a\n- [x] b");
    assert_eq!(to("- a\n1. b\nprose", ListStyle::Bullet), "- a\n- b\n- prose");
    assert_eq!(to("- a\n- b", ListStyle::Bullet), "a\nb");
    assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Task), "a\nb");
    assert_eq!(to("  - a\n  - b", ListStyle::Text), "a\nb");
    let block = "# T\n\n```\ncode\n```\n| a |\n> q\nprose\n\nafter";
    assert_eq!(to(block, ListStyle::Bullet), "# T\n\n```\ncode\n```\n| a |\n> q\n- prose\n\n- after");
    assert_eq!(to(block, ListStyle::Ordered), "# T\n\n```\ncode\n```\n| a |\n> q\n1. prose\n\n2. after");
    assert_eq!(to("# T\n```\n- a\n```", ListStyle::Ordered), "# T\n```\n- a\n```");
    assert_eq!(
        to("- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t\t- e\n- f", ListStyle::Ordered),
        "1. a\n\t1. b\n\t\t1. c\n\t\t\t1. d\n\t\t2. e\n2. f"
    );
    assert_eq!(
        to("1. a\n    1. b\n        1. c\n            1. d", ListStyle::Task),
        "- [ ] a\n    - [ ] b\n        - [ ] c\n            - [ ] d"
    );
    assert_eq!(to("", ListStyle::Bullet), "");
    assert_eq!(to("   ", ListStyle::Bullet), "   ");
    assert_eq!(to("é", ListStyle::Ordered), "1. é");
    let flat = "- a\n- b\n- c";
    assert_eq!(to(&to(flat, ListStyle::Ordered), ListStyle::Bullet), flat);
    assert_eq!(to(&to(flat, ListStyle::Task), ListStyle::Bullet), flat);
    assert_eq!(restyle("  - ab\n\nprose", ListStyle::Ordered).1, vec![(4, 5), (0, 0), (0, 3)]);
}

#[test]
fn renumbers_around_cursor() {
    let (t, c) = renumber("1. a\n1. b\n    - x\n5. c\n\n7. z", 9).unwrap();
    assert_eq!(t, "1. a\n2. b\n    - x\n3. c\n\n7. z");
    assert_eq!(c, 9);
    let (t, c) = renumber("9. a\n9. b", 9).unwrap();
    assert_eq!((t.as_str(), c), ("9. a\n10. b", 10));
    assert_eq!(renumber("1. a\n2. b", 0), None);
    assert_eq!(renumber("prose", 0), None);
}
#[test]
fn reads_and_writes_tables() {
    assert_eq!(classify("| a | b |", false), (Kind::Table, 0));
    assert_eq!(callout("> [!NOTE] title"), Some(2..9));
    assert_eq!(callout("> note"), None);
    let line = r"| a \| b | [[n|alias]] |  | end";
    let found: Vec<&str> = cells(line).into_iter().map(|r| &line[r]).collect();
    assert_eq!(found, [r"a \| b", "[[n|alias]]", "", "end"]);
    assert_eq!(cells("|   |")[0], 2..2);

    let (rows, added) = table("| Who | Age |\n| Brontë |");
    assert!(added);
    assert_eq!(format_table(&rows, ""), "| Who    | Age |\n| ------ | --- |\n| Brontë |     |");
    let text = "  | a   | b   |\n  | :-- | --: |\n  | 1   | 2   |";
    let (rows, added) = table(text);
    assert!(!added);
    assert_eq!(format_table(&rows, "  "), text);
    assert_eq!(format_table(&new_table(2, 2), ""), "|     |     |\n| --- | --- |\n|     |     |");
}
#[test]
fn tables_survive_random_content() {
    const PIECES: &[&str] = &[
        "a",
        "é",
        "Brontë",
        "日本語",
        "😀",
        "x y",
        r"\|",
        "[[note|alias]]",
        "`code`",
        "**bold**",
        "12,5",
        "-",
        ":",
        "http://a.b/c?d=e",
        "",
        "",
        "naïvely long cell text that does not fit on any reasonable page wide ",
    ];
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for case in 0..600 {
        let cols = 1 + next(6);
        let rows = 1 + next(7);
        let cell = |next: &mut dyn FnMut(usize) -> usize| {
            let n = next(4);
            (0..n).map(|_| PIECES[next(PIECES.len())]).collect::<Vec<_>>().join(if next(2) == 0 { "" } else { " " })
        };
        let lines: Vec<String> = (0..rows)
            .map(|_| {
                let n = 1 + next(cols);
                let body = (0..n).map(|_| format!(" {} ", cell(&mut next).trim())).collect::<Vec<_>>().join("|");
                format!("|{body}{}", if next(4) == 0 { "" } else { "|" })
            })
            .collect();
        let (grid, _) = table(&lines.join("\n"));
        let width = grid[0].len();
        assert!(grid.iter().all(|row| row.len() == width), "case {case}: {grid:?}");
        let text = format_table(&grid, "");
        for line in text.lines() {
            assert_eq!(cells(line).len(), width, "case {case}: {line}");
        }
        let (again, added) = table(&text);
        assert!(!added, "case {case}");
        let data = |g: &[Vec<String>]| {
            g.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, r)| r.clone()).collect::<Vec<_>>()
        };
        assert_eq!(data(&again), data(&grid), "case {case}");
        assert_eq!(format_table(&again, ""), text, "case {case}");
        let pasted = paste_grid(&text).unwrap();
        assert_eq!(pasted.len(), grid.len() - 1, "case {case}");
        assert!(pasted.iter().all(|row| row.len() == width), "case {case}");
    }
}

fn grid(text: &str) -> Vec<Vec<String>> {
    table(text).0
}

#[test]
fn edits_a_table_by_rows_and_columns() {
    let t = grid("| Who | Age |\n| :-- | --: |\n| Zoë | 31 |\n| Max | 7 |");
    let flat = |g: &[Vec<String>]| g.iter().map(|r| r.join("|")).collect::<Vec<_>>().join("/");
    assert_eq!(visible_rows(&t), 3);
    assert_eq!(flat(&insert_row(&t, 0)), "Who|Age/:--|--:/|/Zoë|31/Max|7");
    assert_eq!(flat(&insert_row(&t, 2)), "Who|Age/:--|--:/Zoë|31/|/Max|7");
    assert_eq!(flat(&insert_row(&t, 99)), "Who|Age/:--|--:/Zoë|31/Max|7/|");
    assert_eq!(flat(&insert_col(&t, 1)), "Who||Age/:--|---|--:/Zoë||31/Max||7");
    assert_eq!(flat(&insert_col(&t, 9)), "Who|Age|/:--|--:|---/Zoë|31|/Max|7|");
    assert_eq!(flat(&delete_rows(&t, 2..3).unwrap()), "Who|Age/:--|--:/Zoë|31");
    assert_eq!(flat(&delete_rows(&t, 0..1).unwrap()), "Zoë|31/:--|--:/Max|7");
    assert_eq!(flat(&delete_rows(&t, 1..3).unwrap()), "Who|Age/:--|--:");
    assert_eq!(delete_rows(&t, 0..3), None);
    assert_eq!(flat(&delete_cols(&t, 0..1).unwrap()), "Age/--:/31/7");
    assert_eq!(delete_cols(&t, 0..2), None);
    assert_eq!(flat(&move_col(&t, 0, 1)), "Age|Who/--:|:--/31|Zoë/7|Max");
    assert_eq!(flat(&move_row(&t, 1, 2)), "Who|Age/:--|--:/Max|7/Zoë|31");
    assert_eq!(flat(&move_row(&t, 2, 0)), "Max|7/:--|--:/Who|Age/Zoë|31");
    assert_eq!(flat(&duplicate_row(&t, 1)), "Who|Age/:--|--:/Zoë|31/Zoë|31/Max|7");
    assert_eq!(flat(&duplicate_row(&t, 0)), "Who|Age/:--|--:/Who|Age/Zoë|31/Max|7");
    assert_eq!(flat(&duplicate_col(&t, 1)), "Who|Age|Age/:--|--:|--:/Zoë|31|31/Max|7|7");
    let n = grid("| n |\n| - |\n| 10 |\n| |\n| 9 |\n| 2 |");
    assert_eq!(flat(&sort_rows(&n, 0, true)), "n/-/2/9/10/");
    assert_eq!(flat(&sort_rows(&n, 0, false)), "n/-/10/9/2/");
    assert_eq!(flat(&transpose(&t)), "Who|Zoë|Max/---|---|---/Age|31|7");
    for g in [insert_row(&t, 1), insert_col(&t, 0), move_col(&t, 1, 0), transpose(&t)] {
        assert!(g.len() >= 2 && is_dashes(&g[1]) && g.iter().all(|r| r.len() == g[0].len()), "{g:?}");
    }
}

#[test]
fn table_edits_keep_a_valid_grid() {
    let mut seed = 0x9E3779B97F4A7C15u64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for case in 0..400 {
        let (cols, body) = (1 + next(5), next(6));
        let mut g = new_table(cols, 1 + body);
        for row in g.iter_mut().enumerate().filter(|(i, _)| *i != 1).map(|(_, r)| r) {
            row.iter_mut().for_each(|c| *c = ["", "a", "b c", "10", "9"][next(5)].to_string());
        }
        for step in 0..12 {
            let (r, c) = (next(visible_rows(&g) + 1), next(g[0].len() + 1));
            let done = match next(11) {
                0 => Some(insert_row(&g, r)),
                1 => Some(insert_col(&g, c)),
                2 => delete_rows(&g, r..r + 1 + next(2)),
                3 => delete_cols(&g, c..c + 1 + next(2)),
                4 => Some(move_row(&g, r, next(visible_rows(&g) + 1))),
                5 => Some(move_col(&g, c, next(g[0].len() + 1))),
                6 => Some(duplicate_row(&g, r)),
                7 => Some(duplicate_col(&g, c)),
                8 => Some(sort_rows(&g, c, next(2) == 0)),
                9 => Some(transpose(&g)),
                _ => Some(g.clone()),
            };
            let Some(next_grid) = done else { break };
            g = next_grid;
            assert!(
                g.len() >= 2 && is_dashes(&g[1]) && g.iter().all(|row| row.len() == g[0].len() && !row.is_empty()),
                "case {case} step {step}: {g:?}"
            );
            let again = table(&format_table(&g, "")).0;
            assert_eq!((again.len(), again[0].len()), (g.len(), g[0].len()), "case {case} step {step}");
        }
    }
}

#[test]
fn pasted_text_stays_in_its_cell() {
    assert_eq!(cell_text("a|b"), r"a\|b");
    assert_eq!(cell_text(r"a\|b"), r"a\|b");
    assert_eq!(cell_text("one\r\n\r\n  two  \n"), "one two");
    assert_eq!(cell_text("\tx\t"), "x");
    assert_eq!(cell_text("a\tb"), "a b");
    assert_eq!(paste_grid("text\nover two lines"), None);
    assert_eq!(paste_grid("a|b"), None);
    assert_eq!(paste_grid("a\tb\n\nc\t\n"), Some(vec![vec!["a".into(), "b".into()], vec!["c".into(), String::new()]]));
    assert_eq!(paste_grid("1\t2\r\n3\t4"), Some(vec![vec!["1".into(), "2".into()], vec!["3".into(), "4".into()]]));
    assert_eq!(paste_grid("| a | b |\n| :-- | --: |\n| c | d |").unwrap().len(), 2);
    assert_eq!(paste_grid("| a | b |").unwrap(), vec![vec!["a".to_string(), "b".to_string()]]);
    assert_eq!(paste_grid("a\t\"x|y\""), Some(vec![vec!["a".into(), "\"x\\|y\"".into()]]));
}

#[test]
fn copied_cells_are_a_markdown_table_that_pastes_back() {
    let g =
        |rows: &[&[&str]]| rows.iter().map(|r| r.iter().map(|c| c.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(grid_markdown(&[]), "");
    assert_eq!(grid_markdown(&g(&[&["a"]])), "| a   |\n| --- |");
    assert_eq!(grid_markdown(&g(&[&["Who", "Age"], &["Zoë", "31"]])), "| Who | Age |\n| --- | --- |\n| Zoë | 31  |");
    let cases: Vec<Vec<Vec<String>>> = vec![
        g(&[&["a"], &["b"]]),
        g(&[&["", ""], &["", "x"]]),
        g(&[&["a|b", "c\\d"], &["l1\nl2", " pad "], &["😀", "日本語"], &["é", "[[x|y]]"]]),
        g(&[&["h1", "h2"]]),
        vec![(0..30).map(|i| format!("c{i}")).collect(), (0..30).map(|i| i.to_string()).collect()],
        std::iter::once(vec!["k".to_string(), "v".to_string()])
            .chain((0..1000).map(|i| vec![format!("n{i}"), i.to_string()]))
            .collect(),
    ];
    for (n, cells) in cases.iter().enumerate() {
        let text = grid_markdown(cells);
        assert!(text.lines().all(|l| l.starts_with('|') && l.ends_with('|')), "case {n}: {text}");
        let back = paste_grid(&text).unwrap();
        assert_eq!(back.len(), cells.len(), "case {n}");
        let unescaped = |c: &str| c.replace("\\|", "|");
        for (row, want) in back.iter().zip(cells) {
            let want: Vec<String> = want.iter().map(|c| cell_text(c)).collect();
            assert_eq!(
                row.iter().map(|c| unescaped(c)).collect::<Vec<_>>(),
                want.iter().map(|c| unescaped(c)).collect::<Vec<_>>(),
                "case {n}"
            );
        }
        if cells.len() > 1 {
            assert!(paste_table(&text).is_some(), "case {n}");
        }
    }
}

#[test]
fn pastes_tables_from_anywhere() {
    let md = "| a | b |\n|:--|--:|\n| longer | 2 |";
    assert_eq!(paste_table(md).unwrap(), "| a      | b   |\n| :----- | --: |\n| longer | 2   |");
    assert_eq!(paste_table("Who\tAge\nZoë\t31").unwrap(), "| Who | Age |\n| --- | --- |\n| Zoë | 31  |");
    assert_eq!(paste_table("a\nb"), None);
    assert_eq!(paste_table("a\tb\nc"), None);
    assert_eq!(paste_table("a\tb"), None);
    assert_eq!(paste_table("| a | b |"), None);
    assert_eq!(paste_table("\ta\n\tb"), None);
}

#[test]
fn aligns_by_display_width_and_stays_compact_when_wide() {
    let (rows, _) = table("| a | b |\n| 日本 | 😀 |");
    assert_eq!(format_table(&rows, ""), "| a    | b   |\n| ---- | --- |\n| 日本 | 😀  |");
    let long = "x".repeat(120);
    let (rows, _) = table(&format!("| a | b |\n| {long} | c |"));
    assert_eq!(format_table(&rows, ""), format!("| a | b |\n| --- | --- |\n| {long} | c |"));
    let once = format_table(&rows, "");
    assert_eq!(format_table(&table(&once).0, ""), once);
    let (rows, _) = table(&format!("| a | b |\n|:-:|--:|\n| {long} | c |"));
    assert!(format_table(&rows, "").contains("| :-: | --: |"));
}

#[test]
fn finds_checkboxes_anywhere() {
    fn found(line: &str) -> Vec<&str> {
        checkboxes(line, 0).into_iter().map(|r| &line[r]).collect()
    }
    assert_eq!(found("[ ] a [x] b [X]"), ["[ ]", "[x]", "[X]"]);
    assert_eq!(found("| [ ] | done [x] | a |"), ["[ ]", "[x]"]);
    assert_eq!(found("|[ ]|"), ["[ ]"]);
    assert!(found("[[ ]] [x](link) a[ ] [ ]b `[ ]` \\[ ] [y] [  ]").is_empty());
    assert_eq!(checkboxes("- [ ] a [ ] b", 6).len(), 1);
    let mut flags = vec![0u16; 7];
    inline("[x] [ ]", 0, &mut flags);
    assert!(flags[..3].iter().all(|f| f & (MARK | BOLD) == MARK | BOLD));
    assert!(flags[4..].iter().all(|f| f & MARK != 0 && f & BOLD == 0));
}

#[test]
fn shortcuts_agree_with_the_line_by_line_scan() {
    let lines = [
        "",
        "|",
        "| a |",
        "  | a |",
        "\t| a |",
        "- | x",
        "# | x",
        "|---|",
        "```",
        "  ```rust",
        "x ```",
        "``````",
        "$$",
        " $$ ",
        "a $$ b",
        "$$$$",
        "> | q",
        "~~~",
        "---",
        "|-",
        "1. | x",
    ];
    for text in [
        lines.join("\n"),
        lines.join("\n\n"),
        lines.iter().rev().cloned().collect::<Vec<_>>().join("\n"),
        "```\n```".to_string(),
    ] {
        let (fences, dollars) =
            (text.split('\n').filter(|l| is_fence(l)).count(), text.split('\n').filter(|l| l.trim() == "$$").count());
        assert_eq!(count_fences_and_dollars(&text), (fences, dollars), "{text:?}");
    }
    for l in lines {
        assert_eq!(is_table_line(l), classify(l, false).0 == Kind::Table, "{l:?}");
    }
}
