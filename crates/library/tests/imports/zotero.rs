//! The import of a Better BibTeX JSON export.

use library::{
    importers::{plan::PlannedCreate, undo::Renamed},
    zotero_import::import_report_markdown,
};

use super::*;

#[test]
fn the_preview_writes_nothing() {
    let s = zotero_setup(&[]);
    let before = s.files();
    let plan = s.plan().unwrap();
    assert_eq!((plan.updates.len(), plan.creates.len()), (4, 1));
    let preview = import_report_markdown(&plan, &s.choices, None);
    assert!(preview.contains("Dry run: nothing written") && !preview.contains("## Undo"), "{preview}");
    assert!(preview.contains("| Notes updated | 4 |") && preview.contains("| Notes created | 1 |"), "{preview}");
    assert_eq!(s.files(), before);
    assert!(s.vault.disk.log().is_empty());
}

#[test]
fn properties_are_added_bodies_kept_notes_renamed_and_created() {
    let s = zotero_setup(&[]);
    let before = s.files();
    let done = s.import();
    for (was, now) in [
        ("References/doeExampleBook2006.md", "References/doeExampleBook2006.md"),
        ("References/someTalk.md", "References/acmTalk2021.md"),
        ("References/brokenYaml2023.md", "References/brokenYaml2023.md"),
    ] {
        assert_eq!(body(&s.text(now)), body(&before[was]), "{was}: body unchanged");
    }
    let doe = "References/doeExampleBook2006.md";
    assert_eq!(s.prop(doe, "cssclass"), "literature-note", "existing properties kept");
    assert_eq!(s.prop(doe, "citekey"), "doeExampleBook2006");
    assert_eq!(s.list(doe, "authors"), ["[[Jane Doe]]"]);
    assert_eq!(s.list(doe, "translators"), ["[[Gijs de Lange]]"]);
    assert_eq!(s.prop(doe, "owned"), "true");
    assert_eq!(s.prop(doe, "status"), "reviewing");
    assert_eq!(s.list(doe, "collections"), ["[[Climate]]"]);
    assert_eq!(s.list(doe, "attachments"), ["[[doeExampleBook2006.pdf]]"]);
    assert!(!s.text(doe).contains("\npdf:"));
    assert_eq!(s.prop(doe, "added"), "2022-12-14");
    assert_eq!(s.prop(doe, "published"), "2006-03");
    assert_eq!(s.prop(doe, "zotero"), "zotero://select/library/items/AAAAAAA1");

    assert!(!s.has("References/smithOldKey2020.md"));
    let smith = "References/smithNewKey2020.md";
    assert_eq!(s.prop(smith, "citekey"), "smithNewKey2020", "renamed notes take the current key");
    assert_eq!(s.prop(smith, "doi"), "10.1000/abc");
    assert_eq!(s.list("References/acmTalk2021.md", "authors"), ["[[ACM SIGCHI|{ACM SIGCHI}]]"]);

    let repaired = "References/brokenYaml2023.md";
    assert_eq!(s.list(repaired, "aliases"), ["Broken Yaml Post"], "aliases made again from the heading");
    assert_eq!(s.prop(repaired, "cssclass"), "literature-note");
    assert_eq!(s.prop(repaired, "type"), "article");

    let created = "References/newItemNoNote2024.md";
    assert!(s.text(created).contains("## Abstract\nAbstract here."));
    assert!(s.text(created).contains("## Zotero notes\n\nA Zotero note."));
    assert_eq!(s.prop(created, "accessed"), "2024-01-02");

    for same in ["doeExampleBook2006a", "groupItem", "notFromZotero", "deletedItem"] {
        let path = format!("References/{same}.md");
        assert_eq!(s.text(&path), before[&path], "{same} is reported, not written");
    }

    let report = s.text(done.report.as_str());
    assert_eq!(done.report.as_str(), "Zotero import 2026-01-31 1200.md");
    for line in [
        "Written.",
        "| Notes updated | 4 |",
        "| Notes renamed to current citekeys | 2 |",
        "| · matched by filename | 2 |",
        "## Duplicate notes to merge (1)",
        "## Notes from a group library (1)",
        "/Users/x/Downloads/scan.pdf",
        "Export PDF",
        "## Lines lost in repaired frontmatter",
    ] {
        assert!(report.contains(line), "{line} in\n{report}");
    }
    assert_eq!(done.backup.created, [created]);
    let renamed = |from: &str, to: &str| Renamed { from: from.into(), to: to.into() };
    assert_eq!(
        done.backup.renamed,
        [
            renamed("References/smithOldKey2020.md", smith),
            renamed("References/someTalk.md", "References/acmTalk2021.md")
        ]
    );
    assert_eq!(done.backup.report_path, done.report.as_str());
    assert!(s.has(done.backup_path.as_str()));
    assert_eq!(s.library.settings().last_import_backup, done.backup_path.as_str());
    assert!(s.text(SETTINGS_PATH).contains(done.backup_path.as_str()));
}

#[test]
fn a_second_import_changes_nothing() {
    let s = zotero_setup(&[]);
    s.import();
    let after = s.files();
    let again = s.plan().unwrap();
    assert!(again.creates.is_empty() && again.updates.iter().all(|u| u.rename_to.is_none()));
    s.apply(&again).unwrap();
    assert_eq!(s.files(), after);
}

#[test]
fn values_are_kept_unless_those_of_zotero_win_and_a_status_always_is() {
    let mine = ("References/acmTalk2021.md", "---\ntitle: My Better Title\nstatus: reading\n---\n# x\n");
    for wins in [false, true] {
        let mut s = zotero_setup(&[mine]);
        s.choices.zotero_wins = wins;
        s.import();
        let title = if wins { "A Talk Found By Title" } else { "My Better Title" };
        assert_eq!(s.prop(mine.0, "title"), title);
        assert_eq!(s.prop(mine.0, "status"), "reading", "the status is the user's");
        assert_eq!(s.prop(mine.0, "citekey"), "acmTalk2021");
    }
}

#[test]
fn an_undo_restores_every_note_and_trashes_those_created() {
    let s = zotero_setup(&[]);
    let before = s.files();
    s.import();
    let undone = s.undo_last().unwrap();
    assert_eq!((undone.trashed, undone.restored), (1, 4));
    assert!(undone.skipped.is_empty());
    assert_eq!(s.files(), before);
    assert_eq!(s.vault.disk.trashed(), ["References/newItemNoNote2024.md"]);
    assert_eq!(s.library.settings().last_import_backup, "", "it is undone once");
}

#[test]
fn without_a_rename_the_file_name_stays_the_citekey() {
    let mut s = zotero_setup(&[]);
    s.choices.rename_to_current_keys = false;
    let plan = s.plan().unwrap();
    let changes: Vec<_> = plan.report.key_changes.iter().map(|k| (k.note.stem(), &*k.citekey, k.renamed)).collect();
    assert_eq!(changes, [("smithOldKey2020", "smithNewKey2020", false), ("someTalk", "acmTalk2021", false)]);
    s.apply(&plan).unwrap();
    assert_eq!(s.prop("References/smithOldKey2020.md", "citekey"), "smithOldKey2020");
}

#[test]
fn two_imports_in_one_minute_keep_two_backups_and_both_are_undone() {
    let mut s = zotero_setup(&[]);
    let before = s.files();
    let first = s.import().backup_path;
    s.choices.zotero_wins = true;
    s.vault.disk.put("References/acmTalk2021.md", s.text("References/acmTalk2021.md").replace("A Talk", "My Talk"));
    let between = s.files();
    let second = s.import().backup_path;
    assert_ne!(first, second);
    assert_ne!(s.files(), between);
    s.undo(&second).unwrap();
    assert_eq!(s.files(), between);
    // The note edited between the two is the user's: the first undo leaves it, under its old name.
    let undone = s.undo(&first).unwrap();
    assert_eq!(undone.skipped, ["References/someTalk.md"]);
    assert!(s.text("References/someTalk.md").contains("My Talk"));
    let others = |files: BTreeMap<String, String>| -> Vec<_> {
        files.into_iter().filter(|(p, _)| p != "References/someTalk.md").collect()
    };
    assert_eq!(others(s.files()), others(before));
}

#[test]
fn an_undo_never_overwrites_a_note_that_took_an_old_name() {
    let s = zotero_setup(&[]);
    s.import();
    let mine = "My own writing, made after the import.\n";
    s.vault.disk.put("References/smithOldKey2020.md", mine);
    let undone = s.undo_last().unwrap();
    assert_eq!(undone.skipped, ["References/smithNewKey2020.md"]);
    assert_eq!(s.text("References/smithOldKey2020.md"), mine);
    assert!(s.has("References/smithNewKey2020.md"), "the imported note stays where it is");
}

#[test]
fn without_its_report_an_import_can_still_be_undone() {
    let s = zotero_setup(&[]);
    let before = s.files();
    s.vault.disk.fail(Op::Create, "Zotero import 2026-01-31 1200.md", LibraryError::Io("disk full".into()));
    let e = s.apply(&s.plan().unwrap()).unwrap_err().to_string();
    assert!(e.contains("disk full") && e.contains("The notes are imported"), "{e}");
    let undone = s.undo_last().unwrap();
    assert_eq!(undone.trashed, 1);
    assert_eq!(s.files(), before);
}

#[test]
fn an_import_that_fails_partway_is_the_one_undo_takes() {
    let mut s = zotero_setup(&[]);
    s.choices.rename_to_current_keys = false;
    let before = s.files();
    let mut plan = s.plan().unwrap();
    let mut second: PlannedCreate = plan.creates[0].clone();
    second.path = path("References/second.md");
    second.extras.citekey = "second".into();
    plan.creates.push(second);
    s.vault.disk.fail(Op::Create, "References/second.md", LibraryError::Io("write failed".into()));
    let e = s.apply(&plan).unwrap_err().to_string();
    assert!(e.contains("write failed") && e.contains("5/6"), "{e}");
    let log = s.vault.disk.log();
    assert_eq!(log[0], (Op::Create, ".stacks/backups/zotero-import 2026-01-31 1200.json".to_string()));
    assert_eq!(log[1], (Op::Create, SETTINGS_PATH.to_string()), "announced before anything is written");
    assert_eq!(s.undo_last().unwrap().trashed, 1);
    assert_eq!(s.files(), before);
}

#[test]
fn a_file_that_is_not_an_export_is_refused_with_a_reason() {
    for (text, why) in [("[{", "Not valid JSON"), ("{\"a\": 1}", "Not a Better BibTeX JSON export")] {
        let s = setup(&[(EXPORT_PATH, text)], ImportChoices { export_path: EXPORT_PATH.into(), ..zotero_choices() });
        let e = s.plan().unwrap_err().to_string();
        assert!(e.contains("zotero-export.json") && e.contains(why), "{e}");
    }
}
