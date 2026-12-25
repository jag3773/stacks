//! Duplicates and their merge, ported from the plugin's `duplicates.test.ts` and the logic of its
//! `mergeModal.test.ts`.

mod common;

use common::path;
use library::{
    duplicates::{
        ChangeKind, DupNote, DupOptions, MatchKind, MergeChoice, MergeOptions, describe_reason, find_duplicates,
        merge_body, merge_properties, normalize_title, normalize_url, paragraphs, preferred_keeper, split_note,
    },
    library::Properties,
    properties::PropertyNames,
};
use logic::front::{self, PropertyValue};

/// A note from the YAML of its properties.
fn note(at: &str, yaml: &str) -> DupNote {
    DupNote { path: path(at), properties: props(yaml) }
}

fn props(yaml: &str) -> Properties {
    let note = format!("---\n{yaml}\n---\n");
    assert_eq!(front::read_problem(&note), None, "{yaml}");
    front::properties(&note).into()
}

fn groups(notes: &[DupNote]) -> Vec<library::duplicates::DuplicateGroup> {
    let (names, url_properties) = (PropertyNames::default(), ["url".to_string(), "source".to_string()]);
    find_duplicates(notes, &DupOptions { names: &names, url_properties: &url_properties })
}

#[test]
fn a_title_is_compared_without_case_accents_and_punctuation() {
    assert_eq!(normalize_title("  Café: The   Story—Part 1! "), "cafe the story part 1");
}

#[test]
fn a_url_is_compared_with_its_host_in_lower_case_and_no_slash_at_its_end() {
    assert_eq!(normalize_url("HTTPS://Example.ORG/Path/").as_deref(), Some("https://example.org/Path"));
    assert_eq!(normalize_url("https://example.org/a?b=1").as_deref(), Some("https://example.org/a?b=1"));
    assert_eq!(normalize_url("example.org"), None);
    assert_eq!(normalize_url("https://example.org:443/#").as_deref(), Some("https://example.org"));
    assert_eq!(normalize_url("https://exa mple/x/").as_deref(), Some("https://exa mple/x"));
}

#[test]
fn notes_match_on_doi_isbn_url_and_title_with_year_and_say_why() {
    let found = groups(&[
        note("R/a.md", "doi: https://doi.org/10.1000/ABC"),
        note("R/b.md", "doi: 10.1000/abc"),
        note("R/c.md", "isbn: 0-306-40615-2"),
        note("R/d.md", "isbn: 9780306406157"),
        note("R/e.md", "url: https://example.org/x/"),
        note("R/f.md", "source: [https://EXAMPLE.org/x]"),
        note("R/g.md", "title: The Book\nyear: 2020"),
        note("R/h.md", "title: the book.\npublished: 2020-05-01"),
        note("R/i.md", "title: The Book\nyear: 2021"),
        note("R/j.md", "title: Unrelated"),
    ]);
    let shown: Vec<(Vec<String>, Vec<String>)> = found
        .iter()
        .map(|g| {
            let reasons = g.pairs.iter().flat_map(|p| p.reasons.iter().map(describe_reason));
            (g.paths.iter().map(|p| p.to_string()).collect(), reasons.collect())
        })
        .collect();
    let group = |a: &str, b: &str, why: &str| (vec![a.to_string(), b.to_string()], vec![why.to_string()]);
    assert_eq!(
        shown,
        [
            group("R/a.md", "R/b.md", "same DOI 10.1000/abc"),
            group("R/c.md", "R/d.md", "same ISBN 9780306406157"),
            group("R/e.md", "R/f.md", "same URL https://example.org/x"),
            group("R/g.md", "R/h.md", "same title and year: the book (2020)"),
        ]
    );
}

#[test]
fn chains_join_into_one_group_with_every_reason() {
    let found = groups(&[
        note("R/a.md", "doi: 10.1000/x\ntitle: T\nyear: 2000"),
        note("R/b.md", "doi: 10.1000/x\ntitle: T\nyear: 2000"),
        note("R/c.md", "url: https://e.org/1\ntitle: T\nyear: 2000"),
    ]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].paths, ["R/a.md", "R/b.md", "R/c.md"].map(path));
    let ab = found[0].pairs.iter().find(|p| p.a == path("R/a.md") && p.b == path("R/b.md")).unwrap();
    assert_eq!(ab.reasons.iter().map(|r| r.kind).collect::<Vec<_>>(), [MatchKind::Doi, MatchKind::TitleYear]);
}

#[test]
fn a_title_without_a_year_never_matches() {
    assert_eq!(groups(&[note("R/a.md", "title: Same"), note("R/b.md", "title: Same")]), []);
}

#[test]
fn the_note_to_keep_is_the_only_one_named_after_its_citekey() {
    let a = || note("R/smith2020.md", "citekey: smith2020");
    let b = || note("R/smith2020a.md", "citekey: smith2020b");
    assert_eq!(preferred_keeper(&[a(), b()], "citekey"), Some(path("R/smith2020.md")));
    assert_eq!(preferred_keeper(&[b(), note("R/x.md", "citekey: y")], "citekey"), None);
    assert_eq!(preferred_keeper(&[a(), note("R/k.md", "citekey: k")], "citekey"), None);
}

#[test]
fn merging_properties_joins_lists_fills_empty_ones_and_replaces_nothing() {
    let keep =
        props("citekey: a\ntitle: Kept\ncollections: ['[[Climate]]']\ntags: [x]\npublisher: ''\nstatus: reading");
    let drop = props(
        "citekey: b\ntitle: Dropped\ncollections: ['[[climate|C]]', '[[Water]]', '[[water]]']\ntags: '#y'\npublisher: Press\nstatus: queued\npdf: '[[b.pdf]]'\nnothing:",
    );
    let options = MergeOptions { list_properties: &["collections", "tags", "attachments"], skip: &["citekey"] };
    let changes = merge_properties(&keep, &drop, &options);
    let shown: Vec<_> = changes.iter().map(|c| (c.property.as_str(), c.kind, c.value.clone())).collect();
    let list = |items: &[&str]| PropertyValue::List(items.iter().map(|s| s.to_string()).collect());
    assert_eq!(
        shown,
        [
            ("collections", ChangeKind::Union, list(&["[[Climate]]", "[[Water]]"])),
            ("tags", ChangeKind::Union, list(&["x", "#y"])),
            ("publisher", ChangeKind::Fill, "Press".into()),
            ("pdf", ChangeKind::Fill, "[[b.pdf]]".into()),
        ]
    );
    assert_eq!(changes[0].added, list(&["[[Water]]"]));
}

const HEADING: &str = "## Annotations";

#[test]
fn the_annotations_of_the_other_note_fill_an_empty_section() {
    let keep = "# Title\n\n## Annotations\n";
    let block =
        "<!-- stacks:annotations:start -->\n> [!quote] Highlight\n> text\n\n^ann-1\n<!-- stacks:annotations:end -->\n";
    let drop = format!("# Title\n\n## Annotations\n\n{block}");
    let merged = merge_body(keep, &drop, "b", HEADING);
    assert_eq!((merged.annotations_copied, merged.paragraphs_added), (true, 0));
    assert_eq!(merged.body, format!("# Title\n\n## Annotations\n\n{block}"));
    // No such heading: at the end of the note.
    let merged = merge_body("mine", &drop, "b", HEADING);
    assert_eq!(merged.body, format!("mine\n\n## Annotations\n\n{block}"));
}

#[test]
fn only_paragraphs_the_kept_note_lacks_are_added_with_their_heading_outside_the_markers() {
    let keep = "# Title\n\nShared idea.\n\n## Annotations\n\n<!-- stacks:annotations:start -->\n> [!quote] A\n\n^ann-1\n<!-- stacks:annotations:end -->\n";
    let drop = "# Title\n\nShared   idea.\n\n## My thoughts\n\nOnly here.\n\n## Annotations\n\n<!-- stacks:annotations:start -->\n> [!quote] A\n\n^ann-1\n\n> [!quote] B\n\n^ann-2\n<!-- stacks:annotations:end -->\n";
    let merged = merge_body(keep, drop, "smith2020a", HEADING);
    assert_eq!((merged.annotations_copied, merged.paragraphs_added), (false, 3));
    let added = merged.body.strip_prefix(keep).unwrap();
    assert_eq!(
        added,
        "\n## Merged from smith2020a\n\n### My thoughts\n\nOnly here.\n\n### Annotations\n\n> [!quote] B\n\n^ann-2\n"
    );
    assert_eq!(merge_body(keep, keep, "x", HEADING).body, keep, "nothing new: unchanged");
}

#[test]
fn fenced_code_is_copied_whole_with_its_hash_lines() {
    let keep = "# Title\n\nShared.\n";
    let fenced = "```python\n# comment\n\nx = 1\n\n## another comment\n```";
    let tilde = "~~~\n# shell comment\n\n## not a heading\n~~~";
    let drop = format!("# Title\n\nShared.\n\n## Code\n\n{fenced}\n\n{tilde}\n");
    let merged = merge_body(keep, &drop, "b", HEADING);
    assert_eq!(merged.paragraphs_added, 2);
    assert_eq!(merged.body, format!("{keep}\n## Merged from b\n\n### Code\n\n{fenced}\n\n{tilde}\n"));
    assert_eq!(merge_body(&merged.body, &drop, "b", HEADING).body, merged.body, "a second merge adds nothing");
}

#[test]
fn a_fence_ends_only_at_a_fence_of_its_kind_or_the_end() {
    assert_eq!(paragraphs("````\n```\n\n~~~~\n````  \nx\n\ny"), ["````\n```\n\n~~~~\n````  \nx", "y"]);
    assert_eq!(paragraphs("```\na\n\nb\r\n\r\n"), ["```\na\n\nb"]);
    assert_eq!(paragraphs(" a \r\n\r\nb"), [" a", "b"]);
}

#[test]
fn a_note_splits_into_its_properties_and_its_body() {
    let whole = [
        ("---\na: 1\n---\n", "Body"),
        ("", "Body only"),
        ("---\ntitle: a---b\n---\n", "Body"),
        ("---\n---\n", "Body"),
        ("---\r\na: 1\r\n--- \r\n", "\r\nBody"),
        ("\u{feff}---\na: 1\n---\n", "Body"),
        ("---\na: 1\n---", ""),
        ("", "---\nnever closed\n"),
    ];
    for (front, body) in whole {
        assert_eq!(split_note(&format!("{front}{body}")), (front, body));
    }
}

/// The dialog shows the preview of one note to keep at a time: a plan for an earlier choice must never run.
#[test]
fn another_note_to_keep_withdraws_the_plan_until_its_own_is_ready() {
    let (a, b) = (path("References/a.md"), path("References/b.md"));
    let mut choice = MergeChoice::default();
    let first = choice.keep(a.clone());
    assert_eq!(choice.plan(), None);
    assert!(choice.ready(first, "a"));
    assert_eq!(choice.plan(), Some(&"a"));
    // b, then a again, then b: the first plan is no longer offered.
    let late = [b.clone(), a, b.clone()].map(|keep| choice.keep(keep));
    assert_eq!(choice.plan(), None);
    // Previews of earlier choices arrive late, one of them for the same note.
    assert!(!choice.ready(late[0], "old b") && !choice.ready(late[1], "old a"));
    assert_eq!(choice.plan(), None);
    assert!(choice.ready(late[2], "b"));
    assert_eq!((choice.kept(), choice.plan()), (Some(&b), Some(&"b")));
}
