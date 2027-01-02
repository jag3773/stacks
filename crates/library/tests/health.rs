mod common;

use common::path;
use library::{
    duplicates::{DuplicateGroup, DuplicatePair, MatchKind, MatchReason},
    health::{
        AttachmentRepair, Commands, HealthAttachment, HealthFile, HealthInput, HealthNote, HealthOptions, HealthReport,
        ReportContext, check_health, health_report_markdown, problem_count,
    },
    properties::PropertyNames,
    traits::Date,
};
use logic::front;

const DAY: u64 = 86_400_000;
const TODAY: Date = Date { year: 2026, month: 11, day: 9 };

fn now() -> u64 {
    logic::dates::day_number((2026, 11, 9)) as u64 * DAY + 50_700_000
}

fn check(notes: Vec<HealthNote>, files: Vec<HealthFile>) -> HealthReport {
    check_with(notes, files, 365., &["reading"])
}

fn check_with(notes: Vec<HealthNote>, files: Vec<HealthFile>, stale_days: f64, statuses: &[&str]) -> HealthReport {
    let statuses: Vec<String> = statuses.iter().map(|s| s.to_string()).collect();
    let names = PropertyNames::default();
    let options = HealthOptions { names: &names, stale_days, stale_statuses: &statuses, now_ms: now(), today: TODAY };
    check_health(HealthInput { notes, files, duplicates: Vec::new() }, &options)
}

fn note(at: &str, yaml: &str) -> HealthNote {
    let properties = front::properties(&format!("---\n{yaml}\n---\n"));
    let key = properties.iter().find(|(k, _)| k == "citekey").map(|(_, v)| v.text());
    HealthNote {
        path: path(at),
        properties: Ok(properties.into()),
        expected_name: key.clone(),
        attachments: Vec::new(),
        legacy_pdf: None,
        attachment_names: key.into_iter().collect(),
        linked: Vec::new(),
        modified_ms: now(),
    }
}

fn book(key: &str) -> String {
    format!("citekey: {key}\ntype: book\ntitle: T\nauthors: [A B]\nyear: 2020\npublisher: P")
}

fn attached(value: &str, resolves_to: Option<&str>) -> HealthAttachment {
    HealthAttachment { value: value.into(), resolves_to: resolves_to.map(path) }
}

fn files(paths: &[&str]) -> Vec<HealthFile> {
    paths.iter().map(|p| HealthFile { path: path(p), in_attachments: p.starts_with("R/att") }).collect()
}

fn repair(note: &str, file: Option<&str>, previous: Option<&str>, legacy: Option<&str>) -> AttachmentRepair {
    AttachmentRepair {
        note: path(note),
        file: file.map(path),
        previous: previous.map(String::from),
        legacy: legacy.map(String::from),
    }
}

fn report(r: &HealthReport) -> String {
    let commands = Commands {
        check: "Stacks: Check library health",
        relink: "Stacks: Repair attachment links",
        review: "Stacks: Review duplicates",
        merge_current: "Stacks: Merge current",
    };
    let names = PropertyNames::default();
    let context = ReportContext {
        date: "2026-11-09 1405",
        stale_days: 365.,
        commands,
        names: &names,
        legacy_pdf_property: "pdf",
    };
    health_report_markdown(r, &context)
}

#[test]
fn a_clean_library_has_no_problems() {
    let r = check(vec![note("R/a.md", &book("a"))], vec![]);
    assert_eq!((r.checked, problem_count(&r)), (1, 0));
    assert!(report(&r).contains("Nothing to fix."));
}

#[test]
fn citekeys_missing_used_twice_in_any_case_or_unlike_the_file_name() {
    let notes = vec![
        note("R/a.md", &book("a")),
        note("R/A 1.md", &book("A")),
        note("R/none.md", "title: x"),
        note("R/old.md", &book("new")),
    ];
    let r = check(notes, vec![]);
    assert_eq!(r.missing_citekey, [path("R/none.md")]);
    assert_eq!(r.duplicate_citekeys.len(), 1);
    assert_eq!(r.duplicate_citekeys[0].citekey, "A");
    assert_eq!(r.duplicate_citekeys[0].paths, ["R/A 1.md", "R/a.md"].map(path));
    let mismatch: Vec<_> = r.filename_mismatch.iter().map(|m| (m.path.as_str(), m.expected.as_str())).collect();
    assert_eq!(mismatch, [("R/A 1.md", "A"), ("R/old.md", "new")]);
}

#[test]
fn a_note_with_broken_properties_is_reported_and_skips_the_other_checks() {
    let broken = HealthNote { properties: Err("bad indentation\nat line 2".into()), ..note("R/bad.md", "a: 1") };
    let r = check(vec![broken], vec![]);
    assert_eq!(r.broken_properties, [(path("R/bad.md"), "bad indentation\nat line 2".to_string())]);
    assert!(r.missing_citekey.is_empty());
    assert!(report(&r).contains("- [[R/bad|bad]]: bad indentation\n"));
}

#[test]
fn a_broken_link_is_offered_the_file_of_the_same_format_named_after_the_citekey() {
    let with = |n: HealthNote, attachments| HealthNote { attachments, ..n };
    let zip = attached("[[a.zip]]", Some("R/att/a.zip"));
    let notes = vec![
        with(note("R/a.md", &book("a")), vec![attached("[[old.pdf]]", None), zip]),
        with(note("R/b.md", &book("b")), vec![attached("[[gone.pdf]]", None)]),
        with(note("R/c.md", &book("c")), vec![attached("[[Old title.epub|Book]]", None)]),
    ];
    let r = check(notes, files(&["Elsewhere/a.pdf", "R/att/a.pdf", "R/att/a.zip", "R/att/c.pdf", "R/att/c.epub"]));
    let shown: Vec<_> = r
        .unresolved_attachments
        .iter()
        .map(|u| (u.path.as_str(), u.value.as_str(), u.candidate.as_ref().map(|c| c.as_str())))
        .collect();
    assert_eq!(
        shown,
        [
            ("R/a.md", "[[old.pdf]]", Some("R/att/a.pdf")),
            ("R/b.md", "[[gone.pdf]]", None),
            ("R/c.md", "[[Old title.epub|Book]]", Some("R/att/c.epub")),
        ]
    );
    assert_eq!(
        r.repairs,
        [
            repair("R/a.md", Some("R/att/a.pdf"), Some("[[old.pdf]]"), None),
            repair("R/c.md", Some("R/att/c.epub"), Some("[[Old title.epub|Book]]"), None),
            repair("R/c.md", Some("R/att/c.pdf"), None, None),
        ]
    );
    assert_eq!(
        orphans(&r),
        [("R/att/a.pdf", None), ("R/att/a.zip", None), ("R/att/c.epub", None), ("R/att/c.pdf", Some("R/c.md")),]
    );
}

fn orphans(r: &HealthReport) -> Vec<(&str, Option<&str>)> {
    r.orphan_attachments.iter().map(|o| (o.path.as_str(), o.candidate_note.as_ref().map(|n| n.as_str()))).collect()
}

#[test]
fn a_file_no_note_links_is_offered_to_the_note_it_is_named_after() {
    let b = HealthNote {
        attachments: vec![attached("[[b.pdf]]", Some("R/att/b.pdf"))],
        linked: vec![path("R/att/b.pdf")],
        ..note("R/b.md", &book("b"))
    };
    let all = files(&["R/att/a.pdf", "R/att/b.pdf", "R/att/b.epub", "R/att/stray.pdf", "Other/x.pdf"]);
    let r = check(vec![note("R/a.md", &book("a")), b], all);
    assert_eq!(
        orphans(&r),
        [("R/att/a.pdf", Some("R/a.md")), ("R/att/b.epub", Some("R/b.md")), ("R/att/stray.pdf", None),]
    );
    let wanted =
        [repair("R/a.md", Some("R/att/a.pdf"), None, None), repair("R/b.md", Some("R/att/b.epub"), None, None)];
    assert_eq!(r.repairs, wanted);
}

fn legacy(key: &str, value: &str, resolves_to: Option<&str>) -> HealthNote {
    HealthNote {
        legacy_pdf: Some(value.into()),
        attachments: vec![attached(value, resolves_to)],
        linked: resolves_to.map(path).into_iter().collect(),
        ..note(&format!("R/{key}.md"), &format!("{}\npdf: '{value}'", book(key)))
    }
}

#[test]
fn the_old_pdf_property_is_reported_and_moved_by_the_one_repair_of_the_note() {
    let notes = vec![
        legacy("a", "[[a.pdf]]", Some("R/att/a.pdf")),
        legacy("b", "[[old.pdf]]", None),
        legacy("c", "[[gone.pdf]]", None),
    ];
    let r = check(notes, files(&["R/att/a.pdf", "R/att/b.pdf"]));
    let values: Vec<_> = r.legacy_pdf.iter().map(|(p, v)| (p.as_str(), v.as_str())).collect();
    assert_eq!(values, [("R/a.md", "[[a.pdf]]"), ("R/b.md", "[[old.pdf]]"), ("R/c.md", "[[gone.pdf]]")]);
    let wanted = [
        repair("R/a.md", None, None, Some("[[a.pdf]]")),
        repair("R/b.md", Some("R/att/b.pdf"), Some("[[old.pdf]]"), Some("[[old.pdf]]")),
        repair("R/c.md", None, None, Some("[[gone.pdf]]")),
    ];
    assert_eq!(r.repairs, wanted);
}

#[test]
fn a_file_offered_to_a_note_takes_the_move_of_its_old_property_along() {
    let r = check(vec![legacy("a", "[[a.pdf]]", Some("R/att/a.pdf"))], files(&["R/att/a.pdf", "R/att/a.epub"]));
    assert_eq!(r.repairs, [repair("R/a.md", Some("R/att/a.epub"), None, Some("[[a.pdf]]"))]);
}

#[test]
fn only_watched_statuses_go_stale_from_the_last_change_or_the_day_added() {
    let old = now() - 400 * DAY;
    let at = |key: &str, more: &str, modified_ms| HealthNote {
        modified_ms,
        ..note(&format!("R/{key}.md"), &format!("{}\n{more}", book(key)))
    };
    let notes = vec![
        at("a", "status: reading", old),
        at("b", "status: processed", old),
        at("c", "status: reading\nadded: 2026-10-01", old),
        at("d", "status: reading", now() - 10 * DAY),
        at("e", "status: reading\nadded: 2024-01-01", old),
        at("f", "status: reading", 0),
    ];
    let r = check(notes, vec![]);
    let stale: Vec<_> = r.stale.iter().map(|s| (s.path.as_str(), s.status.as_str(), s.days)).collect();
    assert_eq!(stale, [("R/a.md", "reading", 400), ("R/e.md", "reading", 400)]);
    assert!(check_with(vec![at("a", "status: reading", old)], vec![], 0., &["reading"]).stale.is_empty());
    assert_eq!(check_with(vec![at("b", "status: processed", old)], vec![], 365., &[" "]).stale.len(), 1);
    assert_eq!(check_with(vec![at("a", "status: reading\nadded: 2026-09-25", 0)], vec![], 30., &[]).stale[0].days, 45);
}

#[test]
fn types_missing_or_unknown_and_the_fields_a_type_needs() {
    let notes = vec![
        note("R/a.md", "citekey: a\ntitle: T"),
        note("R/b.md", "citekey: b\ntitle: T\ntype: podcast"),
        note("R/c.md", "citekey: c\ntitle: T\ntype: book\nauthors: [A B]"),
        note("R/d.md", "citekey: d\ntype: article\nvolume: 3\npublished: soon"),
        note("R/e.md", "citekey: e\ntitle: T\ntype: article\njournal: '[[J|x]]'\nyear: 2020"),
        note("R/f.md", "citekey: f\ntitle: T\ntype: report"),
    ];
    let r = check(notes, vec![]);
    assert_eq!(r.missing_type, [path("R/a.md")]);
    assert_eq!(r.unknown_type, [(path("R/b.md"), "podcast".to_string())]);
    let missing: Vec<_> =
        r.missing_fields.iter().map(|m| (m.path.stem(), m.kind.as_str(), m.fields.join(", "))).collect();
    assert_eq!(
        missing,
        [
            ("c", "book", "published or year, publisher".to_string()),
            ("d", "article", "title, authors, journal, published or year".to_string()),
            ("f", "report", "authors or editors, published or year".to_string()),
        ]
    );
}

#[test]
fn the_report_links_each_problem_and_names_the_commands_that_fix_them() {
    let mut r = check(vec![legacy("a", "[[x.pdf]]", None), note("R/b.md", &book("b"))], files(&["R/att/a.pdf"]));
    let reasons = vec![MatchReason { kind: MatchKind::Doi, value: "10.1000/x".into() }];
    let (a, b) = (path("R/a.md"), path("R/b.md"));
    let pairs = vec![DuplicatePair { a: a.clone(), b: b.clone(), reasons }];
    r.duplicates = vec![DuplicateGroup { paths: vec![a, b], pairs }];
    let md = report(&r);
    assert!(md.starts_with("# Library health check\n"));
    for part in [
        "| Links in attachments that don't resolve | 1 |",
        "| Notes with the old pdf property | 1 |",
        "- [[R/a|a]]: `[[x.pdf]]`. Found [[R/att/a.pdf|a.pdf]]",
        "Run **Stacks: Repair attachment links** to point these",
        "Run **Stacks: Repair attachment links** to move each into attachments and remove pdf.",
        "- [[R/a|a]] and [[R/b|b]]: same DOI 10.1000/x",
        "**Stacks: Review duplicates**",
    ] {
        assert!(md.contains(part), "{part}\n{md}");
    }
    assert!(!md.contains("Nothing to fix"));
}

#[test]
fn the_report_lists_the_types_it_knows() {
    let md = report(&check(vec![note("R/a.md", "citekey: a\ntype: podcast")], vec![]));
    assert!(md.contains("What a citation of this type needs."), "{md}");
    let line = md.lines().find(|l| l.starts_with("The types are ")).unwrap_or_else(|| panic!("{md}"));
    let mut kinds: Vec<&str> = line.split('`').skip(1).step_by(2).collect();
    kinds.sort_unstable();
    assert_eq!(
        kinds,
        [
            "article",
            "audio",
            "book",
            "chapter",
            "document",
            "image",
            "paper",
            "presentation",
            "reference",
            "report",
            "software",
            "thesis",
            "video",
            "webpage",
        ]
    );
    for kind in &kinds {
        let r = check(vec![note("R/a.md", &format!("citekey: a\ntitle: T\ntype: {kind}"))], vec![]);
        assert!(r.unknown_type.is_empty(), "{kind}");
    }
    assert!(!md.contains("docs/"), "a vault has no such page: {md}");
}

#[test]
fn a_repair_is_offered_only_when_there_is_one() {
    let n = HealthNote {
        attachments: vec![attached("[[a.pdf]]", Some("R/att/a.pdf")), attached("[[gone.pdf]]", None)],
        linked: vec![path("R/att/a.pdf")],
        ..note("R/a.md", &book("a"))
    };
    let r = check(vec![n], files(&["R/att/a.pdf"]));
    assert_eq!(r.unresolved_attachments.len(), 1);
    assert!(r.repairs.is_empty());
    assert_eq!(r.unresolved_attachments[0].candidate, None, "a file is proposed and nothing is repaired");
}
