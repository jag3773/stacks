//! What an import of a bibliography file decides. Ported from the end-to-end tests of the plugin's
//! `importers.test.ts`, up to the point where notes are written.

mod import_support;

use import_support::{Vault, path};
use library::{
    importers::plan::{ImportPlan, KeyChange, MatchedBy, MissingAttachment},
    settings::{CollectionRule, ImportChoices},
};
use logic::front::PropertyValue;

fn choices() -> ImportChoices {
    ImportChoices::default()
}

fn creates(plan: &ImportPlan) -> Vec<&str> {
    plan.creates.iter().map(|c| c.path.as_str()).collect()
}

fn updates(plan: &ImportPlan) -> Vec<(&str, MatchedBy)> {
    plan.updates.iter().map(|u| (u.note.as_str(), u.matched_by)).collect()
}

const SMALL: &[u8] = include_bytes!("fixtures/importers/small.bib");

#[test]
fn a_bibtex_import_creates_links_lists_and_reports() {
    let vault = Vault::with(&[
        ("refs/papers/doe2020.pdf", "%PDF"),
        // It has the ISBN of the book under another name: matched, not made again.
        ("References/My Poe Book.md", "---\nisbn: 978-0143128373\nstatus: reading\n---\n# My Poe Book\n"),
    ]);
    let choices =
        ImportChoices { tag_rules: "Own = owned: true".into(), fallback_status: "queued".into(), ..choices() };
    let plan = vault.plan("library.bib", SMALL, &choices);
    assert_eq!(plan.source, "BibTeX");
    assert_eq!(creates(&plan), ["References/doe2020.md"]);
    assert_eq!(updates(&plan), [("References/My Poe Book.md", MatchedBy::Identifier)]);
    let missing = MissingAttachment { citekey: "doe2020".into(), path: "/Users/x/elsewhere.pdf".into() };
    assert_eq!(plan.report.attachments_not_in_vault, [missing]);
    assert_eq!(plan.report.unmapped.get("shorttitle").unwrap(), &["doe2020"]);
    assert_eq!(plan.report.diagnostics.len(), 1);
    assert!(plan.report.diagnostics[0].problem.contains("isn't closed"));

    let doe = &plan.creates[0].extras;
    assert_eq!(doe.citekey, "doe2020", "the key of the file is kept");
    assert_eq!(plan.creates[0].record.data.authors, ["Jane Doe", "Hans Müller"]);
    assert_eq!(doe.tag_properties, [("owned".to_string(), PropertyValue::Bool(true))]);
    assert_eq!(doe.tags, ["climate"]);
    assert_eq!(doe.status.as_deref(), Some("queued"));
    assert_eq!(doe.attachments, [path("refs/papers/doe2020.pdf")]);
    assert_eq!(doe.zotero, None);
    // Without a rename, the file name stays the citekey and the report has the key of the file.
    assert_eq!(plan.updates[0].extras.citekey, "My Poe Book");
    let change =
        KeyChange { note: path("References/My Poe Book.md"), citekey: "poe1999".into(), renamed: false, reason: None };
    assert_eq!(plan.report.key_changes, [change]);
}

#[test]
fn importing_the_same_file_again_finds_the_same_notes() {
    let mut vault = Vault::default();
    vault.apply(&vault.clone().plan("library.bib", SMALL, &choices()), 9);
    assert_eq!(vault.files.len(), 2);
    let again = vault.plan("library.bib", SMALL, &choices());
    assert!(again.creates.is_empty());
    assert_eq!(
        updates(&again),
        [("References/doe2020.md", MatchedBy::FileName), ("References/poe1999.md", MatchedBy::FileName)]
    );
    assert_eq!(again.report.matched.get(&MatchedBy::FileName), Some(&2));
}

#[test]
fn the_same_work_in_two_formats_is_one_note() {
    let csl = br#"[{"id": "doe2020", "type": "article-journal", "title": "A Study",
        "author": [{"family": "Doe", "given": "Jane"}], "DOI": "10.1000/abc", "issued": {"date-parts": [[2020]]}}]"#;
    let ris = b"TY  - JOUR\nAU  - Doe, Jane\nTI  - A Study\nDO  - 10.1000/ABC\nPY  - 2020\nVL  - 7\nER  - \n";
    let mut vault = Vault::default();
    vault.apply(&vault.clone().plan("a.json", csl, &choices()), 9);
    let plan = vault.plan("b.ris", ris, &choices());
    assert_eq!(plan.source, "RIS");
    assert!(plan.creates.is_empty(), "the RIS record has no ID, but its DOI finds the note");
    assert_eq!(updates(&plan), [("References/doe2020.md", MatchedBy::Identifier)]);
    assert_eq!(plan.updates[0].record.data.volume.as_deref(), Some("7"));
}

#[test]
fn a_record_without_a_key_gets_one_from_the_pattern() {
    let ris = b"TY  - BOOK\nAU  - Poe, Edgar\nTI  - The Raven Book\nPY  - 1845\nER  - \n";
    let plan = Vault::default().plan("x.ris", ris, &choices());
    assert_eq!(plan.creates[0].extras.citekey, "poeRavenBook1845");
    assert_eq!(creates(&plan), ["References/poeRavenBook1845.md"]);
}

#[test]
fn an_import_that_was_stopped_is_finished_by_the_next() {
    let bib: String =
        ["a", "b", "c"].map(|k| format!("@book{{{k}2000, title = {{Book {k}}}, year = 2000}}\n")).concat();
    let mut vault = Vault::default();
    vault.apply(&vault.clone().plan("l.bib", bib.as_bytes(), &choices()), 1);
    let rerun = vault.plan("l.bib", bib.as_bytes(), &choices());
    assert_eq!((rerun.updates.len(), rerun.creates.len()), (1, 2));
}

#[test]
fn an_item_of_a_zotero_group_never_takes_a_personal_note() {
    let csl = br#"[{"id": "http://zotero.org/groups/123/items/ABCD2345", "type": "book", "title": "Group Book"}]"#;
    let personal = "---\ntitle: Personal Book\nzotero: zotero://select/library/items/ABCD2345\n---\n# Personal Book\n";
    let plan = Vault::with(&[("References/Personal.md", personal)]).plan("g.json", csl, &choices());
    assert!(plan.updates.is_empty(), "the personal item ABCD2345 is another one");
    assert_eq!(plan.creates.len(), 1);
    assert_eq!(plan.creates[0].extras.zotero.as_deref(), Some("zotero://select/groups/123/items/ABCD2345"));

    let grouped = "---\nzotero: zotero://select/groups/123/items/ABCD2345\n---\n# Something else\n";
    let plan = Vault::with(&[("References/Grouped.md", grouped)]).plan("g.json", csl, &choices());
    assert_eq!(updates(&plan), [("References/Grouped.md", MatchedBy::ZoteroLink)]);
}

const SAME_TITLES: &[u8] = b"TY  - CHAP\nAU  - Doe, Jane\nTI  - Introduction\nPY  - 2020\nER  - \n\
    TY  - CHAP\nAU  - Roe, Rick\nTI  - Introduction\nPY  - 2021\nER  - ";

#[test]
fn two_works_with_one_title_keep_their_own_notes() {
    let mut vault = Vault::default();
    let first = vault.plan("c.ris", SAME_TITLES, &choices());
    let notes = ["References/doeIntroduction2020.md", "References/roeIntroduction2021.md"];
    assert_eq!(creates(&first), notes);
    let mut interrupted = vault.clone();

    vault.apply(&first, 9);
    let again = vault.plan("c.ris", SAME_TITLES, &choices());
    assert!(again.report.duplicate_records.is_empty() && again.creates.is_empty());
    let found: Vec<_> = again.updates.iter().map(|u| (u.note.as_str(), u.record.data.authors[0].as_str())).collect();
    assert_eq!(found, [(notes[0], "Jane Doe"), (notes[1], "Rick Roe")]);

    interrupted.apply(&first, 1);
    let rerun = interrupted.plan("c.ris", SAME_TITLES, &choices());
    assert!(rerun.report.duplicate_records.is_empty(), "the chapter of Roe is not a double of the one of Doe");
    assert_eq!(updates(&rerun), [(notes[0], MatchedBy::FileName)]);
    assert_eq!(creates(&rerun), [notes[1]]);
}

// Beyond the plugin's own tests -------------------------------------------------------------------

#[test]
fn a_family_name_of_two_words_is_the_same_person() {
    // The alias says how the name splits; the display name alone would give "Márquez".
    let note = "---\ntitle: Cien años\nyear: 1967\nauthors:\n  - \"[[Gabriel García Márquez|García Márquez, Gabriel]]\"\n---\n";
    let ris = "TY  - BOOK\nAU  - García Márquez, Gabriel\nTI  - Cien años\nPY  - 1967\nER  - ";
    let plan = Vault::with(&[("References/renamed by hand.md", note)]).plan("x.ris", ris.as_bytes(), &choices());
    assert_eq!(updates(&plan), [("References/renamed by hand.md", MatchedBy::Title)]);
}

#[test]
fn a_new_note_takes_no_name_in_use_whatever_its_case_or_accents() {
    let vault = Vault::with(&[("References/sub/SMITH2020.md", "x"), ("References/cafe\u{301}2020.md", "x")]);
    let csl = "[{\"id\": \"smith2020\", \"title\": \"A\"}, {\"id\": \"café2020\", \"title\": \"B\"}]";
    let plan = vault.plan("x.json", csl.as_bytes(), &choices());
    assert!(plan.creates.is_empty());
    assert_eq!(plan.updates.len(), 2, "the names are the same: the records belong to these notes");
}

#[test]
fn a_citekey_that_is_no_file_name_makes_a_safe_one_and_stays_whole() {
    let csl = br#"[{"id": "a/b:c", "title": "A"}, {"id": ".hidden", "title": "B"}, {"id": "con", "title": "C"},
        {"id": "..", "title": "D"}, {"id": "a_b_c", "title": "E"}]"#;
    let plan = Vault::default().plan("x.json", csl, &choices());
    let made: Vec<_> = plan.creates.iter().map(|c| (c.path.as_str(), c.extras.citekey.as_str())).collect();
    assert_eq!(
        made,
        [("References/a_b_c.md", "a/b:c"), ("References/con_.md", "con"), ("References/hidden.md", ".hidden")]
    );
    assert_eq!(plan.report.not_created, ["..", "a_b_c"]);
}

#[test]
fn records_that_no_key_can_tell_apart_do_not_stop_the_import() {
    let ris = "TY  - GEN\nER  - \n".repeat(800) + "TY  - BOOK\nTI  - Good\nER  - \n";
    let plan = Vault::default().plan("x.ris", ris.as_bytes(), &choices());
    assert_eq!(plan.creates.len(), 1 + 26 + 26 * 26 + 1);
    assert_eq!(plan.report.not_created.len(), 97);
    assert!(plan.report.diagnostics.iter().any(|d| d.problem == "no citekey is free for untitled"));
}

#[test]
fn the_records_with_one_title_are_told_apart_in_time() {
    let ris: String =
        (0..3_000).map(|i| format!("TY  - CHAP\nAU  - Doe{i}, J\nTI  - Introduction\nER  - \n")).collect();
    let mut vault = Vault::default();
    vault.apply(&vault.clone().plan("x.ris", ris.as_bytes(), &choices()), usize::MAX);
    let start = std::time::Instant::now();
    assert_eq!(vault.plan("x.ris", ris.as_bytes(), &choices()).updates.len(), 3_000);
    assert!(start.elapsed().as_secs() < 60);
}

#[test]
fn a_pattern_or_a_folder_that_cannot_be_used_is_an_error() {
    use library::importers::{
        Importer,
        plan::{ImportOptions, plan_import},
        ris::Ris,
    };
    let parse = || Ris.parse(b"TY  - BOOK\nTI  - T\nER  - ").unwrap();
    let refused = |change: &dyn Fn(&mut library::settings::Settings)| {
        let mut settings = library::settings::Settings::default();
        change(&mut settings);
        let options = ImportOptions { settings: &settings, choices: &choices(), find_attachment: &|_| None };
        plan_import(&Ris, parse(), &[], &options).is_err()
    };
    assert!(refused(&|s| s.citekey_pattern = "nonsense(".into()));
    assert!(refused(&|s| s.references_folder = "/".into()));
    assert!(!refused(&|s| s.citekey_pattern = String::new()), "an empty pattern is the default one");
}

#[test]
fn collections_become_what_their_rules_say() {
    let bib = b"@book{a, title = {T}, groups = {To read, All, Climate}}";
    let rules = [
        ("To read", CollectionRule::Status { status: "queued".into() }),
        ("All", CollectionRule::Drop),
        ("Climate", CollectionRule::Collection),
    ];
    let choices = ImportChoices { collections: rules.map(|(name, rule)| (name.into(), rule)).into(), ..choices() };
    let plan = Vault::default().plan("x.bib", bib, &choices);
    assert_eq!(plan.creates[0].extras.collections, ["Climate"]);
    assert_eq!(plan.creates[0].extras.status.as_deref(), Some("queued"));
    assert_eq!(plan.report.collections, ["All", "Climate", "To read"]);
}
