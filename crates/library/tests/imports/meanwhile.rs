//! The user, or another program, writes while an import runs or before it is undone.

use super::*;

#[test]
fn a_note_edited_while_the_import_runs_keeps_the_edit_and_is_named() {
    let s = zotero_setup(&[]);
    let edited = "---\ntitle: mine\n---\nAn hour of work.\n";
    s.vault.before(move |disk, op, p| {
        // Right after the backup, before any note is written.
        if op == "write" && p.as_str() == SETTINGS_PATH {
            for note in ["doeExampleBook2006", "smithOldKey2020"] {
                disk.put(&format!("References/{note}.md"), edited);
            }
        }
    });
    let done = s.import();
    let left: Vec<_> = done.left.iter().map(|left| left.note.stem()).collect();
    assert_eq!(left, ["doeExampleBook2006", "smithOldKey2020"]);
    assert!(done.left.iter().all(|left| left.why.ends_with("changed on disk")), "{:?}", done.left);
    for note in left {
        assert_eq!(s.text(&format!("References/{note}.md")), edited);
    }
    let report = s.text(done.report.as_str());
    assert!(report.contains("## Notes left as they were (2)") && report.contains("| Notes updated | 2 |"), "{report}");
    // The undo has nothing to say of them.
    s.vault.before(|_, _, _| {});
    assert!(s.undo_last().unwrap().skipped.is_empty());
    assert_eq!(s.text("References/smithOldKey2020.md"), edited);
}

#[test]
fn names_taken_since_the_preview_are_never_overwritten() {
    let s = zotero_setup(&[]);
    let plan = s.plan().unwrap();
    s.vault.disk.put("References/NEWITEMnonote2024.md", "mine");
    s.vault.disk.put("References/smithNewKey2020.md", "mine too");
    let done = s.apply(&plan).unwrap();
    assert_eq!(s.text("References/newItemNoNote2024.md"), "mine");
    assert_eq!(s.text("References/smithNewKey2020.md"), "mine too");
    assert_eq!(s.prop("References/smithOldKey2020.md", "citekey"), "smithOldKey2020", "it keeps its name as its key");
    assert_eq!(done.left.len(), 1);
    assert!(done.backup.created.is_empty() && done.backup.renamed.len() == 1);
}

#[test]
fn notes_edited_after_the_import_are_left_by_the_undo() {
    let s = zotero_setup(&[]);
    s.import();
    let notes = ["References/doeExampleBook2006.md", "References/newItemNoNote2024.md"];
    for note in notes {
        s.vault.disk.put(note, s.text(note) + "\nMy own words.\n");
    }
    let undone = s.undo_last().unwrap();
    assert_eq!(undone.skipped, notes);
    assert_eq!(undone.trashed, 0, "a note with the user's words is not thrown away");
    for note in notes {
        assert!(s.text(note).contains("My own words."));
    }
}

#[test]
fn a_library_that_stops_leaves_an_import_that_can_be_undone() {
    let s = zotero_setup(&[]);
    let before = s.files();
    let library = s.library.clone();
    s.vault.before(move |_, op, _| {
        if op == "rename" {
            library.cancel();
        }
    });
    assert_eq!(s.apply(&s.plan().unwrap()), Err(LibraryError::Cancelled));
    let settings = library::settings::load(&s.vault.disk).unwrap();
    let files: Vec<(String, String)> = s.vault.disk.paths().into_iter().map(|p| (p.clone(), s.text(&p))).collect();
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    // The next launch.
    let next = setup(&files, s.choices.clone());
    next.undo(&path(&settings.last_import_backup)).unwrap();
    assert_eq!(next.files(), before);
}

#[test]
fn settings_that_cannot_be_read_stop_an_import_before_it_starts() {
    let s = zotero_setup(&[(SETTINGS_PATH, "{ half a fi")]);
    let before = s.files();
    assert!(s.apply(&s.plan().unwrap()).is_err());
    assert_eq!(s.files(), before);
    assert_eq!(s.text(SETTINGS_PATH), "{ half a fi");
}

#[test]
fn what_another_device_wrote_in_the_settings_stays() {
    let s = zotero_setup(&[(SETTINGS_PATH, r#"{"citekeyPattern": "auth + year"}"#)]);
    s.import();
    assert!(s.text(SETTINGS_PATH).contains("auth + year"));
    assert_eq!(s.library.settings().citekey_pattern, "auth + year");
}

#[test]
fn a_note_that_is_not_text_is_named_and_the_others_are_imported() {
    let s = zotero_setup(&[]);
    s.vault.disk.put("References/newItemNoNote2024.md", [0xff, 0xfe, 0x00]);
    let done = s.import();
    assert_eq!(done.left.len(), 1);
    assert_eq!(done.left[0].note, path("References/newItemNoNote2024.md"));
    assert_eq!(done.backup.modified.len(), 4);
}

#[test]
fn a_file_that_is_not_a_backup_is_refused() {
    let s = zotero_setup(&[(".stacks/backups/x.json", "{\"created\": 3}")]);
    let before = s.files();
    assert!(s.undo(&path(".stacks/backups/x.json")).is_err());
    assert!(s.undo(&path("nothing.json")).is_err());
    assert_eq!(s.files(), before);
}

#[test]
fn a_page_that_only_links_to_a_renamed_note_is_the_users() {
    let s = zotero_setup(&[("Journal/day.md", "Read [[smithOldKey2020]].\n")]);
    s.import();
    s.vault.disk.put("Journal/day.md", s.text("Journal/day.md") + "More.\n");
    let undone = s.undo_last().unwrap();
    assert!(undone.skipped.is_empty(), "the import wrote nothing there: {undone:?}");
    assert_eq!(s.text("Journal/day.md"), "Read [[smithOldKey2020]].\nMore.\n");
}

#[test]
fn no_link_is_turned_to_a_note_that_took_an_old_name() {
    let doe = "References/doeExampleBook2006.md";
    let s = zotero_setup(&[
        ("Journal/day.md", "Read [[smithOldKey2020]].\n"),
        (doe, "---\ntitle: Example Book\n---\nSee [[smithOldKey2020]].\n"),
    ]);
    s.import();
    s.vault.disk.put("References/smithOldKey2020.md", "Another work.\n");
    let mut skipped = s.undo_last().unwrap().skipped;
    skipped.sort();
    assert_eq!(skipped, [doe, "References/smithNewKey2020.md"]);
    for note in ["Journal/day.md", doe] {
        assert!(s.text(note).contains("[[smithNewKey2020]]"), "{note} still leads to the same work");
    }
}

#[test]
fn a_note_edited_right_after_its_rename_keeps_the_edit_and_its_name_can_come_back() {
    let s = zotero_setup(&[]);
    let edited = "---\ntitle: mine\n---\nAn hour of work.\n";
    s.vault.before(move |disk, op, p| {
        let new = "References/smithNewKey2020.md";
        if op == "read" && p.as_str() == new && disk.text(new).is_some() {
            disk.put(new, edited);
        }
    });
    assert!(matches!(s.apply(&s.plan().unwrap()), Err(LibraryError::Io(_))));
    s.vault.before(|_, _, _| {});
    let undone = s.undo_last().unwrap();
    assert_eq!(undone.skipped, ["References/smithOldKey2020.md"]);
    assert_eq!(s.text("References/smithOldKey2020.md"), edited);
}
