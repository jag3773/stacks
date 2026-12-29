//! Links in a note's text, ported from the plugin's `links.test.ts`.

use library::links::{FoundLink, LinkKind, find_links, retarget, rewrite_links};

fn targets(links: &[FoundLink]) -> Vec<&str> {
    links.iter().map(|l| l.target.as_str()).collect()
}

#[test]
fn find_links_reads_wikilinks_embeds_subpaths_and_aliases() {
    let links = find_links("See [[smith2020]], [[smith2020#Method|the method]] and ![[smith2020#^ann-1]].");
    let read: Vec<_> =
        links.iter().map(|l| (l.kind, l.embed, l.target.as_str(), l.subpath.as_str(), l.display.as_str())).collect();
    assert_eq!(
        read,
        [
            (LinkKind::Wiki, false, "smith2020", "", ""),
            (LinkKind::Wiki, false, "smith2020", "#Method", "|the method"),
            (LinkKind::Wiki, true, "smith2020", "#^ann-1", ""),
        ]
    );
}

#[test]
fn find_links_reads_markdown_links_decoded_and_skips_external_urls() {
    let links =
        find_links("[Smith](References/smith%202020.md#Intro) and [web](https://example.org) [mail](mailto:a@b.c)");
    assert_eq!(targets(&links), ["References/smith 2020.md"]);
    assert_eq!((links[0].subpath.as_str(), links[0].display.as_str()), ("#Intro", "Smith"));
}

#[test]
fn find_links_skips_links_in_code() {
    assert_eq!(targets(&find_links("`[[a]]` and\n\n```\n[[b]]\n```\n\n[[c]]")), ["c"]);
    // A fence left open runs to the end; two backticks close only on two; a blank line ends inline code.
    assert_eq!(targets(&find_links("[[a]]\n~~~é\n[[b]]\n```\n[[c]]")), ["a"]);
    assert_eq!(targets(&find_links("``é ` [[a]]`` [[b]]")), ["b"]);
    assert_eq!(targets(&find_links("`x\n\n[[a]]` [[b]]")), ["a", "b"]);
}

#[test]
fn find_links_finds_links_in_frontmatter_and_keeps_a_tables_escaped_alias_bar() {
    let links = find_links("---\nrelated: \"[[smith2020]]\"\n---\n| a | [[smith2020\\|Smith]] |");
    assert_eq!(targets(&links), ["smith2020", "smith2020"]);
    assert_eq!((links[0].display.as_str(), links[1].display.as_str()), ("", "\\|Smith"));
    assert_eq!(retarget(&links[1], "jones2020"), "[[jones2020\\|Smith]]");
}

#[test]
fn retarget_keeps_embeds_subpaths_aliases_and_a_markdown_links_md() {
    let links = find_links("![[old#^x|alias]] [text](Old%20name.md#Sec)");
    assert_eq!(retarget(&links[0], "new"), "![[new#^x|alias]]");
    assert_eq!(retarget(&links[1], "References/new name"), "[text](References/new%20name.md#Sec)");
}

#[test]
fn find_links_reads_markdown_destinations_with_parentheses_angle_brackets_and_titles() {
    let expected = [
        ("References/Smith (2020).md", "[Smith](References/Smith%20(2020).md)"),
        ("a(1).md", "[esc](a\\(1\\).md)"),
        ("My note (draft).md", "[angle](<My note (draft).md> \"Title\")"),
        ("plain.md", "[t](plain.md 'Title')"),
        ("nested.md", "[p](nested.md (Title))"),
        // Plain spaces are not CommonMark, but a merge must still find these links.
        ("Smith (2020).md", "[space](Smith (2020).md)"),
        ("my note.md", "[space title](my note.md \"Title\")"),
    ];
    let text = expected.map(|(_, written)| written).join(" ");
    let links = find_links(&text);
    let read: Vec<_> = links.iter().map(|l| (l.target.as_str(), l.original.as_str())).collect();
    assert_eq!(read, expected);
    assert_eq!(retarget(&links[5], "new note"), "[space](new%20note.md)");
    assert_eq!(retarget(&links[0], "References/Jones (2020)"), "[Smith](References/Jones%20%282020%29.md)");
}

#[test]
fn rewrite_links_changes_only_the_links_the_predicate_picks_and_counts_them() {
    let (text, count) = rewrite_links("[[old]] [[other]] [[old|Old]] ![[old]]", |l| l.target == "old", "new");
    assert_eq!((text.as_str(), count), ("[[new]] [[other]] [[new|Old]] ![[new]]", 3));
}

#[test]
fn text_that_only_looks_like_a_link_is_left() {
    for text in ["[[", "[a](", "[a](<b", "[a](b \"c", "[a]()", "[a](\\", "[é](é \"\\", "``", "```", "~~~é"] {
        assert!(find_links(text).is_empty(), "{text}");
    }
}

/// The plugin loses it: it takes the text from the note with its code blanked.
#[test]
fn a_rewrite_keeps_code_in_a_link() {
    let (text, count) = rewrite_links("[`é` note](old.md)", |l| l.target == "old.md", "new");
    assert_eq!((text.as_str(), count), ("[`é` note](new.md)", 1));
    let (text, _) = rewrite_links("[x](old.md#Use%20`é`)", |l| l.target == "old.md", "new");
    assert_eq!(text, "[x](new.md#Use%20`é`)");
}

#[test]
fn a_link_written_inside_another_is_not_rewritten_twice() {
    let (text, count) = rewrite_links("[a](b[[old]].md) [[old]]", |_| true, "new");
    assert_eq!((text.as_str(), count), ("[a](new.md) [[new]]", 2));
}

/// The plugin sees only the image, and leaves the link around it broken after a merge.
#[test]
fn an_image_that_is_itself_a_link_gives_both_links() {
    let text = "a [![the cover](img/c%20d.png)](Notes/b.md#x \"t\") [![w](https://e.org/i.png)](b.md) ![e](f.png)](g)";
    let links = find_links(text);
    let found: Vec<_> = links.iter().map(|l| (l.target.as_str(), l.embed, l.display.as_str())).collect();
    let wanted = [
        ("Notes/b.md", false, "![the cover](img/c%20d.png)"),
        ("img/c d.png", true, "the cover"),
        ("b.md", false, "![w](https://e.org/i.png)"),
        ("f.png", true, "e"),
    ];
    assert_eq!(found, wanted);
    assert!(links.iter().all(|l| text[l.start..l.end] == l.original));
    assert_eq!(retarget(&links[0], "z"), "[![the cover](img/c%20d.png)](z.md#x)");
    assert_eq!(retarget(&links[1], "z.png"), "![the cover](z.png)");
}

#[test]
fn an_image_and_the_link_around_it_are_changed_at_once() {
    let (text, count) = rewrite_links("[![x](a.md)](a.md)", |_| true, "b");
    assert_eq!((text.as_str(), count), ("[![x](b.md)](b.md)", 2));
}

#[test]
fn code_that_only_looks_open_hides_no_link() {
    assert_eq!(targets(&find_links("````\n```\n````\n[[a]]\n  ```x``` [[b]]\n")), ["a", "b"]);
    assert_eq!(targets(&find_links("one ` tick\r\n\r\n`code` [[a]] `[[b]]`")), ["a"]);
    // A block in a list is code too.
    assert_eq!(targets(&find_links("- x\n  ```\n  [[a]]\n     ```\n[[b]]")), ["b"]);
}

/// A link a merge does not see is left to the note that goes to the trash.
#[test]
fn links_beside_or_around_other_marks_are_found() {
    for (text, wanted) in [
        ("[[a [[b]]", "b"),
        ("[[a|x] y]]", "a"),
        ("[see ![c](https://e.org/i.png)](n.md)", "n.md"),
        ("[x [y] z](n.md)", "n.md"),
        ("one ` tick\n- [[a]] and ` another", "a"),
        ("one ` tick\n# [[a]] ` b", "a"),
    ] {
        assert_eq!(targets(&find_links(text)), [wanted], "{text}");
    }
}

#[test]
fn a_mark_of_addresses_in_a_name_is_read_and_written_as_one() {
    let links = find_links("[t](c%23d%20%28e%29.md#f%20%28g%29%25)");
    assert_eq!((links[0].target.as_str(), links[0].subpath.as_str()), ("c#d (e).md", "#f (g)%"));
    let new = retarget(&links[0], "n");
    assert_eq!(new, "[t](n.md#f%20%28g%29%25)");
    assert_eq!(find_links(&new)[0].subpath, links[0].subpath);
}

/// Thousands of brackets on one line, as a hostile page may give a clipper.
#[test]
fn a_line_of_brackets_is_read_in_one_go() {
    for part in ["[", "[[", "[[a|", "[a](", "](", "[![", "\\]", "[`"] {
        let start = std::time::Instant::now();
        find_links(&part.repeat(50_000));
        assert!(start.elapsed().as_secs() < 20, "{part}");
    }
}
