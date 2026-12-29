//! The pure rules of an import on notes and tags. Ported from the plugin's `zotero.test.ts`.

use library::importers::plan::{Repaired, TagRule, has_annotations, parse_tag_rules, repair_properties, tag_text};
use logic::{front::PropertyValue, lang::in_english};

#[test]
fn a_section_of_annotations_counts_only_with_highlights() {
    assert!(has_annotations("## Annotations\n> Highlighted 2024-01-01\n"));
    assert!(has_annotations("## Annotations\r\n\r\n> Highlighted\r\n"));
    assert!(has_annotations("## Annotations\n![[x.png]]\n"));
    assert!(!has_annotations("## Annotations\nComment: 11+6 pages\n%% Import Date %%\n"), "a copied Zotero note");
    assert!(!has_annotations("## Notes\n> quote\n"));
    assert!(!has_annotations("## Annotations\n## Notes\n> quote\n"));
}

#[test]
fn a_broken_block_keeps_what_is_valid_and_says_what_is_lost() {
    let Repaired { properties, block, lost } =
        repair_properties("a: 1\naliases:\n  - \"x \"y\" z\"\nb: two", "# Heading\n");
    let heading = || ("aliases".to_string(), PropertyValue::List(vec!["Heading".into()]));
    assert_eq!(properties, [("a".into(), PropertyValue::Number(1.)), ("b".into(), "two".into()), heading()]);
    assert_eq!(block, "a: 1\nb: two\naliases:\n  - Heading\n");
    assert_eq!(lost, ["aliases:", "  - \"x \"y\" z\""]);

    // Lines that end as on Windows are read too.
    let crlf = repair_properties("a: 1\r\ntitle: One: two\r\ntags:\r\n  - x\r\n# why\r\na: 2\r\n", "");
    let tags = PropertyValue::List(vec!["x".into()]);
    assert_eq!(crlf.properties, [("a".into(), PropertyValue::Number(2.)), ("tags".into(), tags)]);
    assert_eq!(crlf.lost, ["title: One: two", "a: 1"]);
    // What is kept stays as it is written, with its comments and its nested values.
    let nested = "# why\na: 1 # one\nn:\n  k: v\n";
    assert_eq!(repair_properties(&format!("{nested}bad: x: y\n"), "").block, nested);
    assert_eq!(repair_properties("aliases: Mine\nx: \"", "# Heading").properties, [("aliases".into(), "Mine".into())]);
}

#[test]
fn tag_rules_are_read_and_the_other_lines_named() {
    let rule = |tag: &str, property: &str, value| TagRule { tag: tag.into(), property: property.into(), value };
    let (rules, errors) =
        in_english(|| parse_tag_rules("Own = owned: true\nrating-* = stars: 5\n# comment\nbad line\nx = : y"));
    assert_eq!(
        rules,
        [rule("own", "owned", PropertyValue::Bool(true)), rule("rating-*", "stars", PropertyValue::Number(5.))]
    );
    assert_eq!(errors, ["\"bad line\" isn't \"tag = property: value\"", "\"x = : y\" isn't \"tag = property: value\""]);
}

#[test]
fn a_tag_keeps_the_marks_of_its_script() {
    assert_eq!(tag_text("#Reviewed in 2024!"), "Reviewed-in-2024");
    assert_eq!(tag_text("हिन्दी बाइबिल"), "हिन्दी-बाइबिल");
}

/// Whatever lines the block holds, the repaired one can be read, and no line disappears without being named.
#[test]
fn a_repaired_block_can_always_be_read() {
    let lines = [
        "a: 1",
        "a: 2",
        "aliases:",
        "  - \"x \"y\" z\"",
        "  - ok",
        "t: One: two",
        "- loose",
        "# c",
        "  ",
        "x: \"",
        "l: [a",
        "n:",
        "  k: v",
        "\"a\": 3",
        "{f: 1}",
        "[g]: 2",
        "? h",
        "...",
        "---x",
        "é: *b",
        "&b c: d",
        "': 1",
        "%y: 1",
        "\tz: 1",
    ];
    let mut seed = 3u32;
    for _ in 0..20_000 {
        let mut raw = String::new();
        for _ in 0..6 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            raw.push_str(lines[(seed >> 8) as usize % lines.len()]);
            raw.push_str(if seed & 1024 == 0 { "\n" } else { "\r\n" });
        }
        let Repaired { properties, block, lost } = repair_properties(&raw, "# Head\n");
        let note = format!("---\n{block}---\n");
        assert_eq!(logic::front::read_problem(&note), None, "{raw:?}\n{block}");
        assert_eq!(logic::front::properties(&note), properties);
        for line in raw.lines().filter(|line| !line.trim().is_empty()) {
            let kept = block.lines().any(|l| l == line) || lost.iter().any(|l| l == line);
            // The empty `aliases:` takes the heading, in the same place.
            assert!(kept || line == "aliases:", "{line:?} of {raw:?}\n{block}");
        }
    }
}
