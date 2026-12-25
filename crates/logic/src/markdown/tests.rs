//! Reading Markdown line by line.

#[test]
fn sets_a_front_matter_key() {
    let note = "---\nauteur: Herbert\ntags: [sf, roman]\nlu:\n  - 2020\n  - 2023\n---\n# Dune\n\nauteur: pas ici\n";
    // Only one key changes, the rest of the file is the same to the byte.
    assert_eq!(
        set_front(note, "auteur", " Frank Herbert "),
        note.replacen("auteur: Herbert", "auteur: Frank Herbert", 1)
    );
    assert_eq!(set_front(note, "auteur", "Herbert"), note);
    // A list stays a list, in the style it was written.
    assert_eq!(set_front(note, "tags", "sf,classique"), note.replace("[sf, roman]", "[sf, classique]"));
    assert_eq!(set_front(note, "lu", "2024"), note.replace("  - 2020\n  - 2023\n", "  - 2024\n"));
    // Missing key: added at the end of the front matter, created if there is none; empty: nothing.
    assert_eq!(set_front(note, "note", "9"), note.replace("---\n# Dune", "note: 9\n---\n# Dune"));
    assert_eq!(set_front("# Emma\n", "note", "10"), "---\nnote: 10\n---\n# Emma\n");
    assert_eq!(set_front("# Emma\n", "note", " "), "# Emma\n");
    // Value emptied: the key goes, and the front matter with its last key.
    assert_eq!(set_front(note, "lu", ""), note.replace("lu:\n  - 2020\n  - 2023\n", ""));
    assert_eq!(set_front("---\nnote: 9\n---\n# Emma\n", "note", ""), "# Emma\n");
    assert_eq!(set_front("---\r\nnote: 9\r\n---\r\n# Emma", "note", "8"), "---\r\nnote: 8\r\n---\r\n# Emma");

    let keys = ["Note".to_string(), "auteur".into(), "note".into()];
    let row = ["Dune".to_string(), "Herbert".into(), "9".into()];
    assert!(row_kept(&keys, &row, "") && row_kept(&keys, &row, "herb") && row_kept(&keys, &row, " Auteur: HER "));
    assert!(!row_kept(&keys, &row, "note:herb") && !row_kept(&keys, &row, "austen") && row_kept(&keys, &row, "note:9"));
}

use super::*;

#[test]
fn classifies_lines() {
    assert_eq!(classify("# Titre", false), (Kind::Heading(1), 2));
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
    assert_eq!(classify("texte", false), (Kind::Para, 0));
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
    let text = "[[Test]] et [[test|alias]], [[ Test#titre]] `[[Test]]`\n```\n[[Test]]\n```\n[[Testé]] [[Test]]";
    let want = "[[Essai]] et [[Essai|alias]], [[ Essai#titre]] `[[Test]]`\n```\n[[Test]]\n```\n[[Testé]] [[Essai]]";
    assert_eq!(relink(text, "Test", "Essai").as_deref(), Some(want));
    assert_eq!(relink(text, "Autre", "Essai"), None);
    // A stray fence opens no block: the links after it are renamed, as headings and embeds see them.
    assert_eq!(relink("```\n[[Test]]", "Test", "Essai").as_deref(), Some("```\n[[Essai]]"));
    // A renamed image: both spellings follow, the rest of the line too.
    let text = "![a](img/Le%20chat.png \"t\") ![[le chat.png|300]] le chat.png";
    let want = "![a](img/Un%20chien.png \"t\") ![[Un chien.png|300]] le chat.png";
    assert_eq!(relink(text, "Le chat.png", "Un chien.png").as_deref(), Some(want));
    assert_eq!(index("![x](img/Le%20chat.png)\n![[B.svg]]").1, ["le chat.png", "b.svg"]);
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
    // `==text==`: marks dimmed, text highlighted; `<u>text</u>`: underlined.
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
    // Not an operator `==`, nor a single `==`, nor a `<u>` never closed, nor a lone `</u>`.
    for line in [
        "a == b == c",
        "a ==b",
        "x==y==z",
        "====",
        "a === b ===",
        "<u>ouvert",
        "fermé</u>",
        "base64 abc== et def== fin",
        "?q==a&r==b",
    ] {
        assert!(on(line).iter().all(|x| x & (HIGHLIGHT | UNDER) == 0 && *x & DIM == 0), "{line}: {:?}", on(line));
    }
    // The `{==`…`==}` of a comment stay a comment, even next to a highlight.
    let line = "==a== puis {==mot==}{>>note<<} et ==b==";
    let f = on(line);
    assert!(
        f[2] == HIGHLIGHT && f[line.find("mot").unwrap()] == 0 && f[line.find("b==").unwrap()] == HIGHLIGHT,
        "{f:?}"
    );
    let f = on("==a {==mot==}{>>n<<}");
    assert!(f.iter().all(|x| x & HIGHLIGHT == 0), "an opener without a clean closer: {f:?}");
    // In inline code, nothing changes; with other styles, flags add up.
    assert!(on("`==a==` `<u>b</u>`").iter().all(|x| x & (HIGHLIGHT | UNDER) == 0));
    let f = on("**==a <u>é</u>==**");
    assert_eq!(f[4] & (BOLD | HIGHLIGHT), BOLD | HIGHLIGHT);
    assert_eq!(f[9] & (BOLD | HIGHLIGHT | UNDER), BOLD | HIGHLIGHT | UNDER);
}

#[test]
fn tags_are_found_outside_code() {
    let found =
        |line: &str, table: bool| tags(line, table).into_iter().map(|r| line[r].to_string()).collect::<Vec<_>>();
    assert_eq!(found("un #test et #a/b-c, #é", false), ["#test", "#a/b-c", "#é"]);
    assert_eq!(found("#seul", false), ["#seul"]);
    assert_eq!(found("`#code` et #vrai", false), ["#vrai"]);
    for none in ["", "#", "# titre", "a#b", "#123", "##x", "vide `#a #b`"] {
        assert!(found(none, false).is_empty(), "{none}");
    }
    assert_eq!(found("| #a | b #c |", true), ["#a", "#c"]);
}

#[test]
fn highlights_in_color() {
    let on = |line: &str| flags(line, 0);
    // `<mark>` and `<mark class="color">` highlight like `==`, marks dimmed; an unknown color is not a color.
    for line in ["a <mark>b c</mark> d", "a <mark class=\"green\">b c</mark> d"] {
        let f = on(line);
        let at = line.find("b c").unwrap();
        assert!(
            f[at..at + 3].iter().all(|x| *x == HIGHLIGHT) && f[at - 1] == DIM && f[0] == 0 && *f.last().unwrap() == 0,
            "{line} {f:?}"
        );
    }
    for line in [
        "<mark class=\"rouge\">x</mark>",
        "<mark>jamais fermé",
        "</mark> seul",
        "<markdown>x</mark>",
        "<mark class=\"green>x</mark>",
    ] {
        assert!(on(line).iter().all(|x| x & HIGHLIGHT == 0), "{line}");
    }
    // A highlight opened by `==` does not close with `</mark>`, nor the reverse.
    assert!(on("==a</mark> b==")[2..].iter().take(8).all(|x| x & HIGHLIGHT != 0));
    assert!(on("<mark>a== b</mark>").iter().skip(6).take(5).all(|x| x & HIGHLIGHT != 0));
    // The colors read for painting, and the marks written.
    let line = "a ==b== <mark class=\"blue\">c</mark> <mark>d</mark> <mark class=\"purple\">é</mark>";
    let got: Vec<_> = highlights(line, false).into_iter().map(|(r, color)| (&line[r], color)).collect();
    assert_eq!(got, [("b", 0), ("c", 2), ("d", 0), ("é", 4)]);
    assert_eq!(mark_signs(0), ("==".to_string(), "=="));
    assert_eq!(mark_signs(3), ("<mark class=\"pink\">".to_string(), "</mark>"));
    assert_eq!(mark_signs(99).0, "<mark class=\"purple\">");
    for color in 0..MARKS.len() {
        let (open, close) = mark_signs(color);
        let line = format!("un {open}mot{close} ici");
        let at = line.find("mot").unwrap();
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
    assert_eq!(found("- ==puce== et", false), ["puce"]);
    assert_eq!(found("==a **b** c== d", false), ["a **b** c"]);
    assert_eq!(found("**==a==**", false), ["a"]);
    assert_eq!(found("| ==Titre== | autre | ==é🙂== |", true), ["Titre", "é🙂"]);
    // Nothing to paint: no `==`, a single one, an address, a comment, code.
    for line in ["", "a b", "a == b", "abc== et def==", "{==mot==}{>>n<<}", "`==a==`", "==a"] {
        assert!(found(line, false).is_empty(), "{line}");
    }
}

#[test]
fn finds_the_marks_to_remove() {
    let cut = |line: &str, sel: Range<usize>, flag: u16| unmark(line, &flags(line, 0), sel, flag);
    // A cursor in the span, at its edge, or between its marks; outside everything, nothing.
    assert_eq!(cut("a **bc** d", 5..5, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 4..4, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 6..6, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a ****", 4..4, BOLD), Some((2..4, 4..6)));
    assert_eq!(cut("a **bc** d", 0..0, BOLD), None);
    assert_eq!(cut("a **bc** d", 9..9, BOLD), None);
    assert_eq!(cut("a **bc** d", 8..8, BOLD), None);
    // A selection: entirely in the span (marks included or not), otherwise nothing.
    assert_eq!(cut("a **bc** d", 4..6, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 2..8, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 4..5, BOLD), Some((2..4, 6..8)));
    assert_eq!(cut("a **bc** d", 0..6, BOLD), None);
    assert_eq!(cut("a **bc** d", 4..10, BOLD), None);
    assert_eq!(cut("a **bc** d", 2..4, BOLD), None);
    // Each style has its marks; another style is not removed.
    assert_eq!(cut("~~x~~", 2..3, STRIKE), Some((0..2, 3..5)));
    assert_eq!(cut("==x==", 2..2, HIGHLIGHT), Some((0..2, 3..5)));
    assert_eq!(cut("<u>x</u>", 3..4, UNDER), Some((0..3, 4..8)));
    assert_eq!(cut("a `x` b", 3..3, CODE), Some((2..3, 4..5)));
    assert_eq!(cut("*x* et _y_", 1..1, ITALIC), Some((0..1, 2..3)));
    assert_eq!(cut("*x* et _y_", 8..8, ITALIC), Some((7..8, 9..10)));
    assert_eq!(cut("**x**", 2..3, ITALIC), None);
    // Nested styles: bold around italic, and italic inside bold.
    assert_eq!(cut("**a *b* c**", 3..3, BOLD), Some((0..2, 9..11)));
    assert_eq!(cut("**a *b* c**", 5..5, BOLD), Some((0..2, 9..11)));
    assert_eq!(cut("**a *b* c**", 5..6, ITALIC), Some((4..5, 6..7)));
    assert_eq!(cut("<u>**é**</u>", 5..7, BOLD), Some((3..5, 7..9)));
    assert_eq!(cut("<u>**é**</u>", 5..7, UNDER), Some((0..3, 9..13)));
    // Non-ASCII text around: bytes, not characters.
    let line = "日本 ==語 é🙂== fin";
    let at = line.find("é").unwrap();
    assert_eq!(
        cut(line, at..at, HIGHLIGHT),
        Some((
            line.find("==").unwrap()..line.find("==").unwrap() + 2,
            line.rfind("==").unwrap()..line.rfind("==").unwrap() + 2
        ))
    );
    // An unclosed span is not one.
    assert_eq!(cut("a **bc d", 5..5, BOLD), None);
    assert_eq!(cut("", 0..0, BOLD), None);
}

#[test]
fn colors_code() {
    let line = r#"let x = f("a // b", 42); // fin"#;
    let mut f = vec![0u16; line.len()];
    code(line, "rust", &mut f);
    assert_eq!((f[0], f[4], f[8]), (KEYWORD, 0, 0));
    assert!(f[10..18].iter().all(|&x| x == STRING));
    assert_eq!((f[20], f[25]), (NUMBER, DIM | ITALIC | QUIET));
    // A lifetime is not a string; `#` comments in Python, not in Rust.
    let line = "fn f<'a>(x: &'a str) # '\\n'";
    let mut f = vec![0u16; line.len()];
    code(line, "rust", &mut f);
    assert!(f[3..21].iter().all(|&x| x == 0) && f[23] == STRING);
    code(line, "python", &mut f);
    assert_eq!(f[21], DIM | ITALIC | QUIET);
}

#[test]
fn finds_code_blocks() {
    let text = "a\n```rust\nun\ndeux\n```\nb\n```\nouvert";
    assert_eq!(code_block(text, 10).map(|r| &text[r]), Some("un\ndeux"));
    assert_eq!(code_block(text, 16).map(|r| &text[r]), Some("un\ndeux"));
    // Outside a block, on a fence, or after a ``` never closed.
    assert_eq!((code_block(text, 0), code_block(text, 3), code_block(text, 30)), (None, None, None));
}

#[test]
fn finds_symbols_and_images() {
    let line = "a -> b != c `x -> y` <-> --> !== [[a->b]]";
    let mut f = vec![0u16; line.len()];
    inline(line, 0, &mut f);
    assert_eq!(symbols(line, 0, &f), vec![(2, 2, "→"), (7, 2, "≠"), (21, 3, "↔")]);
    let image = |line: &str| super::image(line).map(|image| (image.range, image.path));
    assert_eq!(image("voir ![un chat](img/le%20chat.png \"titre\") ici"), Some((5..42, "img/le chat.png".into())));
    assert_eq!(image("![[photo.jpg|300]]"), Some((0..18, "photo.jpg".into())));
    assert_eq!((image("![]()"), image("[lien](a.png)")), (None, None));
    assert_eq!(math("soit $x^2$ et $y$"), Some((5..10, "x^2", false)));
    assert_eq!(math("$$ \\frac{1}{2} $$"), Some((0..17, "\\frac{1}{2}", true)));
    assert_eq!((math("$5 et $10"), math("5 $ et 10 $"), math("prix : 3$")), (None, None, None));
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
    assert_eq!(body_start(&format!("{front}# Titre\n\nCorps\n")), format!("{front}# Titre\n\n").len());
    assert_eq!(body_start("# Titre\nCorps"), "# Titre\n".len());
    // Nothing after the title: the end of the note.
    assert_eq!(body_start("# Titre\n\n"), "# Titre\n\n".len());
    assert_eq!(body_start("# Titre"), "# Titre".len());
    assert_eq!(body_start(""), 0);
    assert_eq!(body_start(&format!("{front}seul")), format!("{front}seul").len());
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
    let block = "---\ntags: [a]\n# pas un titre\n---\n";
    let text = format!("{block}# Titre\n[[Vieux]] #tag\n");
    assert_eq!(front_matter(&text), block.len());
    assert_eq!(front_matter("---\r\na: 1\r\n...\r\nsuite"), "---\r\na: 1\r\n...\r\n".len());
    assert_eq!(front_matter("---\na: 1\n---"), "---\na: 1\n---".len());
    // Not on line 1, or never closed: ordinary text (the `---` line stays a rule).
    for plain in ["", "---", "---\na: 1\n", "\n---\na\n---\n", "# T\n---\na\n---\n", "----\na\n---\n"] {
        assert_eq!(front_matter(plain), 0, "{plain:?}");
    }
    // No heading, tag or link to rewrite in the block; the rest of the note reads as before.
    assert_eq!(headings(&text), [(1, "Titre", block.len())]);
    let linked = "---\nvoir: \"[[Vieux]]\" #non\n---\n[[Vieux]] #oui\n".to_string();
    assert_eq!(index(&linked), (vec!["oui".to_string()], vec!["vieux".to_string()]));
    assert_eq!(relink(&linked, "vieux", "Neuf").unwrap(), "---\nvoir: \"[[Vieux]]\" #non\n---\n[[Neuf]] #oui\n");
    assert_eq!(relink("---\nvoir: \"[[Vieux]]\"\n---\nrien\n", "vieux", "Neuf"), None);
    // Front matter tags and aliases, in their three spellings.
    let inline =
        "---\ntags: [projet, \"#idée\", projet]\naliases: Stacks app, 'Stacks'\ntagsx: [non]\n---\n#corps #projet\n";
    assert_eq!(index(inline).0, ["projet", "idée", "corps"]);
    assert_eq!(aliases(inline), ["Stacks app", "Stacks"]);
    let dashes = "---\naliases:\n  - \"Un nom\"\n  - Autre\ntags:\n- a\n---\n";
    assert_eq!(
        (aliases(dashes), index(dashes).0),
        (vec!["Un nom".to_string(), "Autre".to_string()], vec!["a".to_string()])
    );
    assert!(aliases("aliases: [hors bloc]\n").is_empty() && aliases("---\naliases:\n---\n").is_empty());
}

#[test]
fn lists_headings() {
    let text = "# Un\ntexte #pas\n\n### Trois ##\n```\n# code\n```\n| # | t |\n#serré\n## Deux\n```\n# après un bloc jamais fermé\n";
    let third = text.find("###").unwrap();
    assert_eq!(
        headings(text),
        [
            (1, "Un", 0),
            (3, "Trois ##", third),
            (2, "Deux", text.find("## Deux").unwrap()),
            (1, "après un bloc jamais fermé", text.rfind("# ").unwrap())
        ]
    );
    assert!(headings("```\n# a\n```\n```\n# b\n```").is_empty());
}

#[test]
fn fills_a_template() {
    let at = |t: &str| fill(t, "Plan", "2026-10-13", "09:05");
    assert_eq!(at("# {{title}}\n{{date}} {{time}}\n"), ("# Plan\n2026-10-13 09:05\n".to_string(), 24));
    // The cursor: at the first mark, which disappears; without a mark, at the end.
    assert_eq!(at("a {{cursor}}b {{cursor}}c"), ("a b c".to_string(), 2));
    assert_eq!(at("fin"), ("fin".to_string(), 3));
    // Case and spaces do not count; an unknown word, or a brace never closed, stays.
    assert_eq!(at("{{ Title }}|{{DATE}}|{{ time }}").0, "Plan|2026-10-13|09:05");
    assert_eq!(at("{{inconnu}} et {{title").0, "{{inconnu}} et {{title");
    assert_eq!(at("{{}} {{ }}").0, "{{}} {{ }}");
    // What is inserted is not reread, and Unicode goes through: title with braces, accents, emojis.
    assert_eq!(fill("{{title}}", "{{date}} é😀", "d", "t"), ("{{date}} é😀".to_string(), "{{date}} é😀".len()));
    assert_eq!(fill("é {{cursor}}😀 {{title}}", "日本", "", ""), ("é 😀 日本".to_string(), "é ".len()));
    // Empty, and many braces: `{{{title}}}` leaves one brace on each side.
    assert_eq!(at(""), (String::new(), 0));
    assert_eq!(at("{{{title}}}").0, "{{{title}}}");
    assert_eq!(at("{{title}}{{title}}").0, "PlanPlan");
}

#[test]
fn makes_a_template_of_a_note() {
    assert_eq!(templatize("# Réunion\n\nOrdre du jour\n"), "# {{title}}\n\nOrdre du jour\n");
    // No title: one is added; the front matter stays at the top; a `#` in a code block is not a heading.
    assert_eq!(templatize("texte"), "# {{title}}\n\ntexte");
    assert_eq!(templatize("---\ntags: [a]\n---\n# Nom\nsuite"), "---\ntags: [a]\n---\n# {{title}}\nsuite");
    assert_eq!(templatize("---\ntags: [a]\n---\ntexte"), "---\ntags: [a]\n---\n# {{title}}\n\ntexte");
    assert_eq!(templatize("```\n# code\n```\n"), "# {{title}}\n\n```\n# code\n```\n");
    assert_eq!(templatize(""), "# {{title}}\n\n");
    // A `##` is not the title; without a final line break, the title is still replaced.
    assert_eq!(templatize("## Deux\n# Un"), "## Deux\n# {{title}}");
    // Filled afterwards, it gives back a note titled with the chosen name.
    assert_eq!(fill(&templatize("# Réunion\nx"), "Lundi", "", "").0, "# Lundi\nx");
}

#[test]
fn restyles_lines_into_lists() {
    let to = |block: &str, style| restyle(block, style).0;
    assert_eq!(to("a\nb", ListStyle::Bullet), "- a\n- b");
    // Indents kept, numbering per level.
    assert_eq!(to("- a\n  - b\n  - c\n- d", ListStyle::Ordered), "1. a\n  1. b\n  2. c\n2. d");
    assert_eq!(to("1. a\n   2. b", ListStyle::Bullet), "- a\n   - b");
    // A checked box stays checked from one task to the other, not from one list to the other.
    assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Ordered), "1. a\n2. b");
    assert_eq!(to("- a\n- [x] b", ListStyle::Task), "- [ ] a\n- [x] b");
    // A mixed selection takes the requested style; already in that style, it becomes text again.
    assert_eq!(to("- a\n1. b\ntexte", ListStyle::Bullet), "- a\n- b\n- texte");
    assert_eq!(to("- a\n- b", ListStyle::Bullet), "a\nb");
    assert_eq!(to("- [x] a\n- [ ] b", ListStyle::Task), "a\nb");
    assert_eq!(to("  - a\n  - b", ListStyle::Text), "a\nb");
    // Headings, tables, quotes, code and empty lines stay as they are.
    let block = "# T\n\n```\ncode\n```\n| a |\n> q\ntexte\n\nsuite";
    assert_eq!(to(block, ListStyle::Bullet), "# T\n\n```\ncode\n```\n| a |\n> q\n- texte\n\n- suite");
    assert_eq!(to(block, ListStyle::Ordered), "# T\n\n```\ncode\n```\n| a |\n> q\n1. texte\n\n2. suite");
    assert_eq!(to("# T\n```\n- a\n```", ListStyle::Ordered), "# T\n```\n- a\n```");
    // Four levels, and tabs for indent: one counter per level, which restarts when going back up.
    assert_eq!(
        to("- a\n\t- b\n\t\t- c\n\t\t\t- d\n\t\t- e\n- f", ListStyle::Ordered),
        "1. a\n\t1. b\n\t\t1. c\n\t\t\t1. d\n\t\t2. e\n2. f"
    );
    assert_eq!(
        to("1. a\n    1. b\n        1. c\n            1. d", ListStyle::Task),
        "- [ ] a\n    - [ ] b\n        - [ ] c\n            - [ ] d"
    );
    // A single line, empty or made of spaces; a one-character text.
    assert_eq!(to("", ListStyle::Bullet), "");
    assert_eq!(to("   ", ListStyle::Bullet), "   ");
    assert_eq!(to("é", ListStyle::Ordered), "1. é");
    // A round trip gives back the original list.
    let flat = "- a\n- b\n- c";
    assert_eq!(to(&to(flat, ListStyle::Ordered), ListStyle::Bullet), flat);
    assert_eq!(to(&to(flat, ListStyle::Task), ListStyle::Bullet), flat);
    // Start of the content before and after, to restore the cursor.
    assert_eq!(restyle("  - ab\n\ntexte", ListStyle::Ordered).1, vec![(4, 5), (0, 0), (0, 3)]);
}

#[test]
fn renumbers_around_cursor() {
    let (t, c) = renumber("1. a\n1. b\n    - x\n5. c\n\n7. z", 9).unwrap();
    assert_eq!(t, "1. a\n2. b\n    - x\n3. c\n\n7. z");
    assert_eq!(c, 9);
    let (t, c) = renumber("9. a\n9. b", 9).unwrap();
    assert_eq!((t.as_str(), c), ("9. a\n10. b", 10));
    assert_eq!(renumber("1. a\n2. b", 0), None);
    assert_eq!(renumber("texte", 0), None);
}
#[test]
fn reads_and_writes_tables() {
    assert_eq!(classify("| a | b |", false), (Kind::Table, 0));
    assert_eq!(callout("> [!NOTE] titre"), Some(2..9));
    assert_eq!(callout("> note"), None);
    // An escaped `|` or one inside a link does not separate; the final `|` is optional.
    let line = r"| a \| b | [[n|alias]] |  | fin";
    let found: Vec<&str> = cells(line).into_iter().map(|r| &line[r]).collect();
    assert_eq!(found, [r"a \| b", "[[n|alias]]", "", "fin"]);
    assert_eq!(cells("|   |")[0], 2..2);

    // Aligned columns, dashes added under the header, rows completed.
    let (rows, added) = table("| Nom | Âge |\n| Élodie |");
    assert!(added);
    assert_eq!(format_table(&rows, ""), "| Nom    | Âge |\n| ------ | --- |\n| Élodie |     |");
    // The requested alignment is kept; an already formatted table does not move.
    let text = "  | a   | b   |\n  | :-- | --: |\n  | 1   | 2   |";
    let (rows, added) = table(text);
    assert!(!added);
    assert_eq!(format_table(&rows, "  "), text);
    assert_eq!(format_table(&new_table(2, 2), ""), "|     |     |\n| --- | --- |\n|     |     |");
}
/// Several hundred random tables (fixed seed): varied
/// cells (accents, ideographs, emojis, `\|`, aliased links, code, empty or
/// very long), irregular rows. The written table reads back identically,
/// keeps the same number of cells everywhere, and no longer moves once formatted.
#[test]
fn tables_survive_random_content() {
    const PIECES: &[&str] = &[
        "a",
        "é",
        "Élodie",
        "日本語",
        "😀",
        "x y",
        r"\|",
        "[[note|alias]]",
        "`code`",
        "**gras**",
        "12,5",
        "-",
        ":",
        "http://a.b/c?d=e",
        "",
        "",
        "très long texte de cellule qui ne tient sur aucune page raisonnable ",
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
        // Irregular rows, without a final `|` one time in four.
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
        // Same number of cells on each row, whatever the content.
        for line in text.lines() {
            assert_eq!(cells(line).len(), width, "case {case}: {line}");
        }
        // Read back, the written table gives the same cells, and the same text.
        let (again, added) = table(&text);
        assert!(!added, "case {case}");
        // The dash line reads back at its written width; the rest identically.
        let data = |g: &[Vec<String>]| {
            g.iter().enumerate().filter(|(i, _)| *i != 1).map(|(_, r)| r.clone()).collect::<Vec<_>>()
        };
        assert_eq!(data(&again), data(&grid), "case {case}");
        assert_eq!(format_table(&again, ""), text, "case {case}");
        // Pasted from another table, it stays a grid of the same shape.
        let pasted = paste_grid(&text).unwrap();
        assert_eq!(pasted.len(), grid.len() - 1, "case {case}");
        assert!(pasted.iter().all(|row| row.len() == width), "case {case}");
    }
}

/// A test table written as Markdown, read back as a grid.
fn grid(text: &str) -> Vec<Vec<String>> {
    table(text).0
}

#[test]
fn edits_a_table_by_rows_and_columns() {
    let t = grid("| Nom | Âge |\n| :-- | --: |\n| Léa | 31 |\n| Max | 7 |");
    let flat = |g: &[Vec<String>]| g.iter().map(|r| r.join("|")).collect::<Vec<_>>().join("/");
    assert_eq!(visible_rows(&t), 3);
    // Insert: never before the header, never past the end.
    assert_eq!(flat(&insert_row(&t, 0)), "Nom|Âge/:--|--:/|/Léa|31/Max|7");
    assert_eq!(flat(&insert_row(&t, 2)), "Nom|Âge/:--|--:/Léa|31/|/Max|7");
    assert_eq!(flat(&insert_row(&t, 99)), "Nom|Âge/:--|--:/Léa|31/Max|7/|");
    assert_eq!(flat(&insert_col(&t, 1)), "Nom||Âge/:--|---|--:/Léa||31/Max||7");
    assert_eq!(flat(&insert_col(&t, 9)), "Nom|Âge|/:--|--:|---/Léa|31|/Max|7|");
    // Delete: the header goes with its row, the next one becomes it; nothing left: the table goes.
    assert_eq!(flat(&delete_rows(&t, 2..3).unwrap()), "Nom|Âge/:--|--:/Léa|31");
    assert_eq!(flat(&delete_rows(&t, 0..1).unwrap()), "Léa|31/:--|--:/Max|7");
    assert_eq!(flat(&delete_rows(&t, 1..3).unwrap()), "Nom|Âge/:--|--:");
    assert_eq!(delete_rows(&t, 0..3), None);
    assert_eq!(flat(&delete_cols(&t, 0..1).unwrap()), "Âge/--:/31/7");
    assert_eq!(delete_cols(&t, 0..2), None);
    // Move: alignment follows its column, the header goes to the row that takes its place.
    assert_eq!(flat(&move_col(&t, 0, 1)), "Âge|Nom/--:|:--/31|Léa/7|Max");
    assert_eq!(flat(&move_row(&t, 1, 2)), "Nom|Âge/:--|--:/Max|7/Léa|31");
    assert_eq!(flat(&move_row(&t, 2, 0)), "Max|7/:--|--:/Nom|Âge/Léa|31");
    // Duplicate.
    assert_eq!(flat(&duplicate_row(&t, 1)), "Nom|Âge/:--|--:/Léa|31/Léa|31/Max|7");
    assert_eq!(flat(&duplicate_row(&t, 0)), "Nom|Âge/:--|--:/Nom|Âge/Léa|31/Max|7");
    assert_eq!(flat(&duplicate_col(&t, 1)), "Nom|Âge|Âge/:--|--:|--:/Léa|31|31/Max|7|7");
    // Sort: the header stays, the sort is natural, empty cells stay at the end in both directions.
    let n = grid("| n |\n| - |\n| 10 |\n| |\n| 9 |\n| 2 |");
    assert_eq!(flat(&sort_rows(&n, 0, true)), "n/-/2/9/10/");
    assert_eq!(flat(&sort_rows(&n, 0, false)), "n/-/10/9/2/");
    // Transpose: the first row becomes the header.
    assert_eq!(flat(&transpose(&t)), "Nom|Léa|Max/---|---|---/Âge|31|7");
    // A single header, two body rows: everything stays a valid grid.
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
        // A random sequence of gestures: the grid stays rectangular, with its dashes, or disappears.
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
                "case {case} geste {step}: {g:?}"
            );
            // Written then read back, it does not change shape.
            let again = table(&format_table(&g, "")).0;
            assert_eq!((again.len(), again[0].len()), (g.len(), g[0].len()), "case {case} geste {step}");
        }
    }
}

#[test]
fn pasted_text_stays_in_its_cell() {
    assert_eq!(cell_text("a|b"), r"a\|b");
    assert_eq!(cell_text(r"a\|b"), r"a\|b");
    assert_eq!(cell_text("une\r\n\r\n  deux  \n"), "une deux");
    assert_eq!(cell_text("\tx\t"), "x");
    assert_eq!(cell_text("a\tb"), "a b");
    assert_eq!(paste_grid("texte\nsur deux lignes"), None);
    assert_eq!(paste_grid("a|b"), None);
    assert_eq!(paste_grid("a\tb\n\nc\t\n"), Some(vec![vec!["a".into(), "b".into()], vec!["c".into(), String::new()]]));
    assert_eq!(paste_grid("1\t2\r\n3\t4"), Some(vec![vec!["1".into(), "2".into()], vec!["3".into(), "4".into()]]));
    // The dashes of a Markdown table are not data.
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
    assert_eq!(grid_markdown(&g(&[&["Nom", "Âge"], &["Léa", "31"]])), "| Nom | Âge |\n| --- | --- |\n| Léa | 31  |");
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
        // Every line is a table line, in one piece, however the cells look.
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
        // Outside a table, it is a table again.
        if cells.len() > 1 {
            assert!(paste_table(&text).is_some(), "case {n}");
        }
    }
}

#[test]
fn pastes_tables_from_anywhere() {
    let md = "| a | b |\n|:--|--:|\n| longue | 2 |";
    assert_eq!(paste_table(md).unwrap(), "| a      | b   |\n| :----- | --: |\n| longue | 2   |");
    // Cells from a web page or spreadsheet: the first row is the header.
    assert_eq!(paste_table("Nom\tÂge\nLéa\t31").unwrap(), "| Nom | Âge |\n| --- | --- |\n| Léa | 31  |");
    // No columns, unequal columns, a single line or indented code: text.
    assert_eq!(paste_table("a\nb"), None);
    assert_eq!(paste_table("a\tb\nc"), None);
    assert_eq!(paste_table("a\tb"), None);
    assert_eq!(paste_table("| a | b |"), None);
    assert_eq!(paste_table("\ta\n\tb"), None);
}

#[test]
fn aligns_by_display_width_and_stays_compact_when_wide() {
    // An ideograph and an emoji take two columns.
    let (rows, _) = table("| a | b |\n| 日本 | 😀 |");
    assert_eq!(format_table(&rows, ""), "| a    | b   |\n| ---- | --- |\n| 日本 | 😀  |");
    // Too wide to stay aligned: a single space around each cell.
    let long = "x".repeat(120);
    let (rows, _) = table(&format!("| a | b |\n| {long} | c |"));
    assert_eq!(format_table(&rows, ""), format!("| a | b |\n| --- | --- |\n| {long} | c |"));
    // Rewritten, it no longer moves.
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
    assert_eq!(found("| [ ] | fait [x] | a |"), ["[ ]", "[x]"]);
    assert_eq!(found("|[ ]|"), ["[ ]"]);
    // No link, no stuck word, no code, no escape, no other content.
    assert!(found("[[ ]] [x](lien) a[ ] [ ]b `[ ]` \\[ ] [y] [  ]").is_empty());
    // The checkbox of a list task is the marker's, which is skipped.
    assert_eq!(checkboxes("- [ ] a [ ] b", 6).len(), 1);
    // A checked box is bold.
    let mut flags = vec![0u16; 7];
    inline("[x] [ ]", 0, &mut flags);
    assert!(flags[..3].iter().all(|f| f & (MARK | BOLD) == MARK | BOLD));
    assert!(flags[4..].iter().all(|f| f & MARK != 0 && f & BOLD == 0));
}

/// The shortcuts that avoid classifying each line say the same as `classify` and `is_fence`.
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
