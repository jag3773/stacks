//! Undoing an import. Ported from the tests of the plugin's `zotero.test.ts` and `importers.test.ts` on
//! what undo decides; the writing comes with the import itself.

mod import_support;

use std::collections::BTreeMap;

use import_support::Vault;
use library::{
    importers::undo::{ImportBackup, Renamed, SavedNote, Stopped, fingerprint},
    settings::ImportChoices,
};
use logic::path::VaultPath;

fn saved(path: &str, text: &str, written: &str) -> SavedNote {
    SavedNote { path: path.into(), text: text.into(), written: Some(fingerprint(written)) }
}

fn renamed(from: &str, to: &str) -> Renamed {
    Renamed { from: from.into(), to: to.into() }
}

/// An import that changed `kept`, changed and renamed `old`, and created `made`.
fn backup() -> ImportBackup {
    ImportBackup {
        version: 1,
        created: vec!["R/made.md".into()],
        modified: vec![saved("R/kept.md", "kept", "kept+"), saved("R/old.md", "old", "old+")],
        renamed: vec![renamed("R/old.md", "R/new.md")],
        ..ImportBackup::default()
    }
}

fn vault(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect()
}

#[test]
fn undo_renames_back_restores_and_trashes() {
    let now = vault(&[("R/kept.md", "kept+"), ("R/new.md", "old+"), ("R/made.md", "made")]);
    let steps = backup().undo(|path| now.get(path).cloned());
    assert_eq!(steps.renames, [renamed("R/old.md", "R/new.md")]);
    assert_eq!(steps.restores, backup().modified);
    assert_eq!(steps.trash, ["R/made.md"]);
    assert!(steps.skipped.is_empty());
}

#[test]
fn undo_never_replaces_a_note_that_took_an_old_place() {
    let now = vault(&[("R/kept.md", "kept+"), ("R/new.md", "old+"), ("R/old.md", "My own writing")]);
    let steps = backup().undo(|path| now.get(path).cloned());
    assert!(steps.renames.is_empty() && steps.trash.is_empty());
    assert_eq!(steps.restores, [saved("R/kept.md", "kept", "kept+")]);
    assert_eq!(steps.skipped, ["R/new.md"]);
}

#[test]
fn undo_leaves_a_note_edited_since_the_import() {
    let now = vault(&[("R/kept.md", "kept+ and an hour of work"), ("R/new.md", "old+")]);
    let steps = backup().undo(|path| now.get(path).cloned());
    assert_eq!(steps.restores, [saved("R/old.md", "old", "old+")]);
    assert_eq!(steps.skipped, ["R/kept.md"]);
}

#[test]
fn renames_that_follow_each_other_are_undone_in_reverse() {
    let backup = ImportBackup {
        renamed: vec![renamed("R/b.md", "R/c.md"), renamed("R/a.md", "R/b.md")],
        modified: vec![saved("R/a.md", "a", "a+"), saved("R/b.md", "b", "b+")],
        ..ImportBackup::default()
    };
    let now = vault(&[("R/b.md", "a+"), ("R/c.md", "b+")]);
    let steps = backup.undo(|path| now.get(path).cloned());
    assert_eq!(steps.renames, [renamed("R/a.md", "R/b.md"), renamed("R/b.md", "R/c.md")]);
    assert_eq!((steps.restores.len(), steps.skipped.len()), (2, 0));
}

#[test]
fn the_backup_of_a_plan_holds_every_note_before_it_changes() {
    let vault = Vault::with(&[("References/a.md", "mine")]);
    let plan =
        vault.plan("x.json", br#"[{"id": "a", "title": "A"}, {"id": "b", "title": "B"}]"#, &ImportChoices::default());
    let backup = ImportBackup::new(&plan, "2026-01-31 1200", |p: &VaultPath| vault.files.get(p.as_str()).cloned());
    assert_eq!(backup.modified, [SavedNote { path: "References/a.md".into(), text: "mine".into(), written: None }]);
    assert!(backup.created.is_empty() && backup.renamed.is_empty());
}

#[test]
fn the_backup_is_the_json_of_the_plugin() {
    let plugin = r#"{"version":1,"date":"2026-01-31 1200","reportPath":"r.md","created":["a"],"modified":[{"path":"p","text":"t"}],"renamed":[{"from":"x","to":"y"}],"stopped":{"done":1,"total":3}}"#;
    let backup: ImportBackup = serde_json::from_str(plugin).unwrap();
    assert_eq!(backup.stopped, Some(Stopped { done: 1, total: 3 }));
    assert_eq!(serde_json::to_string(&backup).unwrap(), plugin);
}
