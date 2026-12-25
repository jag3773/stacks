//! An import, and its undo, stopped at each of their operations in turn.

use super::{crashing::Failure, *};

/// Notes that link to those the import renames, in every way that a rename may spell anew.
const LINKS: &[(&str, &str)] = &[
    (
        "Journal/day.md",
        "Read [[References/smithOldKey2020|Smith]] and [[someTalk#Part]].\r\n\r\n![[smithOldKey2020.md]] \
         `[[someTalk]]` [talk](../References/someTalk.md)",
    ),
    // Links to a note that does not exist yet, but will have this name.
    ("Journal/wish.md", "One day: [[acmTalk2021]], and [[newItemNoNote2024]]."),
    // Written by the import, and linking to a note it renames.
    (
        "References/doeExampleBook2006.md",
        "---\ntitle: Example Book\nrelated: \"[[References/someTalk]]\"\n---\n[[smithOldKey2020]]\n",
    ),
    // Links to itself.
    (
        "References/smithOldKey2020.md",
        "---\naliases: [Changed Key Article]\n---\n[x](zotero://select/library/items/AAAAAAA2) [[smithOldKey2020#a]]\n",
    ),
];

fn operations(s: &Setup, work: impl FnOnce(&Setup)) -> usize {
    s.vault.heal();
    work(s);
    s.vault.count()
}

/// The plan, made before anything can fail.
fn plan() -> ImportPlan {
    let plan = zotero_setup(LINKS).plan().unwrap();
    assert_eq!((plan.updates.len(), plan.creates.len()), (4, 1));
    plan
}

#[test]
fn links_to_renamed_notes_follow_and_come_back_as_they_were() {
    let s = zotero_setup(LINKS);
    let before = s.files();
    s.import();
    assert!(s.text("Journal/day.md").contains("[[smithNewKey2020|Smith]]"));
    let undone = s.undo_last().unwrap();
    assert!(undone.skipped.is_empty(), "{undone:?}");
    assert_eq!(s.files(), before);
}

#[test]
fn whatever_operation_an_import_stops_at_the_undo_restores_every_byte() {
    let plan = plan();
    let all = operations(&zotero_setup(LINKS), |s| drop(s.apply(&plan).unwrap()));
    assert!(all > 30, "{all} operations");
    for failure in [Failure::Kill, Failure::KillInRename, Failure::Once] {
        for at in 0..all {
            let s = zotero_setup(LINKS);
            let before = s.files();
            s.vault.fail_at(at, failure);
            let result = s.apply(&plan);
            // The index alone may do without an answer.
            assert!(result.is_err() || failure == Failure::Once, "{failure:?} at {at}: {result:?}");
            s.vault.heal();
            // After a kill the settings are read again from the disk.
            let settings = library::settings::load(&s.vault.disk).unwrap();
            if settings.last_import_backup.is_empty() {
                assert_eq!(s.files(), before, "{failure:?} at {at}: changed before it was announced");
                continue;
            }
            let undone = s.undo(&path(&settings.last_import_backup)).unwrap();
            assert!(undone.skipped.is_empty(), "{failure:?} at {at}: {undone:?}");
            assert_eq!(s.files(), before, "{failure:?} at {at}");
        }
    }
}

#[test]
fn whatever_operation_an_import_stops_at_the_next_import_finishes_it() {
    let whole = zotero_setup(LINKS);
    whole.import();
    let plan = plan();
    let all = operations(&zotero_setup(LINKS), |s| drop(s.apply(&plan).unwrap()));
    for at in 0..all {
        let s = zotero_setup(LINKS);
        s.vault.fail_at(at, Failure::Kill);
        let _ = s.apply(&plan);
        s.vault.heal();
        s.import();
        assert_eq!(s.files(), whole.files(), "at {at}");
    }
}

#[test]
fn whatever_operation_an_undo_stops_at_another_undo_finishes_it() {
    let imported = || {
        let s = zotero_setup(LINKS);
        let before = s.files();
        let backup = s.import().backup_path;
        (s, before, backup)
    };
    let (s, _, backup) = imported();
    let all = operations(&s, |s| drop(s.undo(&backup).unwrap()));
    for failure in [Failure::Kill, Failure::KillInRename, Failure::Once] {
        for at in 0..all {
            let (s, before, backup) = imported();
            s.vault.fail_at(at, failure);
            assert!(s.undo(&backup).is_err(), "{failure:?} at {at}");
            s.vault.heal();
            let undone = s.undo(&backup).unwrap();
            assert!(undone.skipped.is_empty(), "{failure:?} at {at}: {undone:?}");
            assert_eq!(s.files(), before, "{failure:?} at {at}");
        }
    }
}
