//! Imports into vaults that are hard to handle: names used twice, old line ends, broken properties, many
//! notes, an import dropped in the middle or running twice.

use std::{
    pin::pin,
    task::{Context, Poll, Waker},
};

use futures::future::join;

use super::*;

/// A record of Zotero and the note an older key named.
fn item(key: &str, title: &str, id: &str) -> String {
    format!(
        r#"{{"itemType":"book","key":"{id}","itemKey":"{id}","citationKey":"{key}","title":"{title}","date":"2020"}}"#
    )
}

fn renaming(items: &[String], files: &[(&str, &str)]) -> Setup {
    let export = format!(r#"{{"items":[{}]}}"#, items.join(","));
    let mut all = vec![(EXPORT_PATH, export.as_str())];
    all.extend(files);
    setup(&all, ImportChoices { export_path: EXPORT_PATH.into(), ..zotero_choices() })
}

#[test]
fn two_notes_with_one_name_in_two_folders_are_renamed_and_come_back() {
    let link = |id: &str| format!("[Item in Zotero](zotero://select/library/items/{id})\n");
    let (one, two) = (link("AAAAAAA1"), link("AAAAAAA2"));
    let third = format!("{}See [[References/a/old]] and [[References/b/old]].\n", link("AAAAAAA3"));
    let s = renaming(
        &[item("first2020", "One", "AAAAAAA1"), item("second2020", "Two", "AAAAAAA2"), item("z2020", "Z", "AAAAAAA3")],
        &[("References/a/old.md", &one), ("References/b/old.md", &two), ("References/z2020.md", &third)],
    );
    let before = s.files();
    let done = s.import();
    assert!(done.left.is_empty(), "{:?}", done.left);
    assert!(s.text("References/z2020.md").contains("See [[first2020]] and [[second2020]]"));
    let undone = s.undo_last().unwrap();
    assert!(undone.skipped.is_empty(), "{undone:?}");
    assert_eq!(s.files(), before);
}

#[test]
fn every_kind_of_text_keeps_its_bytes_and_comes_back() {
    let link = "[Item in Zotero](zotero://select/library/items/AAAAAAA1)";
    let bodies = [
        format!("\u{feff}---\r\nstatus: x # mine\r\ntags: [ a,b ]\r\n---\r\nText  \r\n{link}\r\n"),
        format!("\u{feff}---\naliases:\n  - \"A \"b\" c\"\nstatus: x\n---\nText\n{link}"),
        format!("---\r\naliases:\r\n  - \"A \"b\" c\"\r\nstatus: x\r\n---\r\nText\r\n{link}"),
        format!("---\nstatus: x\n---\nText\r\nmixed\n{link}\n\n\n"),
        format!("---\n---\n{link}"),
        format!("\u{feff}{link}\r\nno properties\r\n"),
        format!("---\nstatus: never closed\n{link}\n"),
        format!("{link}\u{2028}\u{85}\n---\nnot: properties\n---\n"),
    ];
    for text in &bodies {
        let s = renaming(&[item("new2020", "One", "AAAAAAA1")], &[("References/old.md", text)]);
        let before = s.files();
        let done = s.import();
        if done.left.is_empty() {
            let now = s.text("References/new2020.md");
            assert_eq!(get_property(&now, "citekey").map(|v| v.text()), Some("new2020".into()), "{text:?} {now:?}");
            assert_eq!(now.starts_with('\u{feff}'), text.starts_with('\u{feff}'), "{text:?} {now:?}");
            let from = text.find("Text").or(text.find(link)).unwrap();
            assert!(now.ends_with(&text[from..]), "{text:?} became {now:?}");
        } else {
            assert_eq!(s.text("References/old.md"), *text, "left, so untouched");
        }
        s.undo_last().unwrap();
        assert_eq!(s.files(), before, "{text:?}");
    }
}

#[test]
fn a_name_taken_since_the_preview_is_not_said_to_be_given() {
    let s = zotero_setup(&[]);
    let plan = s.plan().unwrap();
    s.vault.disk.put("References/smithNewKey2020.md", "mine");
    let report = s.text(s.apply(&plan).unwrap().report.as_str());
    let line = report.lines().find(|line| line.contains("smithOldKey2020]] →")).unwrap();
    assert!(!line.contains("(renamed)"), "{line}");
    let line = report.lines().find(|line| line.contains("someTalk]] →")).unwrap();
    assert!(line.contains("(renamed)"), "{line}");
}

#[test]
fn settings_changed_in_the_middle_leave_an_import_that_can_be_undone() {
    let s = zotero_setup(&[]);
    let before = s.files();
    let library = s.library.clone();
    s.vault.before(move |_, op, _| {
        if op == "rename" {
            let mut settings = Settings::clone(&library.settings());
            settings.property_names.set(library::properties::PropertyKey::Title, "Titre");
            library.set_settings(settings);
        }
    });
    let plan = s.plan().unwrap();
    // Killed at the end, so that the backup says only what was foreseen.
    s.vault.heal();
    let whole = zotero_setup(&[]);
    whole.vault.heal();
    whole.apply(&plan).unwrap();
    s.vault.fail_at(whole.vault.count() - 2, crashing::Failure::Kill);
    let _ = s.apply(&plan);
    s.vault.heal();
    s.vault.before(|_, _, _| {});
    let undone = s.undo_last().unwrap();
    assert!(undone.skipped.is_empty(), "{undone:?}");
    assert_eq!(s.files(), before);
}

/// Work polled `polls` times, while another operation holds the library at each of its waits, then dropped.
#[test]
fn an_import_dropped_at_any_wait_can_be_undone() {
    let plan = zotero_setup(&[]).plan().unwrap();
    for polls in 1..12 {
        let s = zotero_setup(&[]);
        let before = s.files();
        let mut progress = |_, _| {};
        {
            let run = Run { time: None, progress: &mut progress, stop: &|| false };
            let mut work = pin!(zotero_import::apply(&s.library, &plan, &s.choices, run));
            let mut cx = Context::from_waker(Waker::noop());
            for _ in 0..polls {
                let held = common::run(s.library.exclusive()).unwrap();
                // It waits for its turn; then another one asks before it goes on.
                assert!(work.as_mut().poll(&mut cx).is_pending());
                let mut next = pin!(s.library.exclusive());
                let _ = next.as_mut().poll(&mut cx);
                drop(held);
                if let Poll::Ready(done) = work.as_mut().poll(&mut cx) {
                    done.unwrap();
                    break;
                }
            }
        }
        let last = s.library.settings().last_import_backup.clone();
        if !last.is_empty() {
            assert!(s.undo(&path(&last)).unwrap().skipped.is_empty(), "{polls}");
        }
        assert_eq!(s.files(), before, "{polls}");
    }
}

#[test]
fn two_imports_at_once_write_each_note_once_and_both_are_undone() {
    let s = zotero_setup(&[]);
    let before = s.files();
    let plan = s.plan().unwrap();
    let (mut a, mut b) = (|_, _| {}, |_, _| {});
    let run_a = Run { time: None, progress: &mut a, stop: &|| false };
    let run_b = Run { time: None, progress: &mut b, stop: &|| false };
    let held = common::run(s.library.exclusive()).unwrap();
    let mut both = pin!(join(
        zotero_import::apply(&s.library, &plan, &s.choices, run_a),
        zotero_import::apply(&s.library, &plan, &s.choices, run_b),
    ));
    assert!(both.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
    drop(held);
    let (a, b) = common::run(both);
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_ne!(a.backup_path, b.backup_path);
    let one = zotero_setup(&[]);
    one.import();
    assert_eq!(s.files(), one.files());
    s.undo(&b.backup_path).unwrap();
    s.undo(&a.backup_path).unwrap();
    assert_eq!(s.files(), before);
}

#[test]
fn a_large_library_is_imported_and_undone() {
    const NOTES: usize = 600;
    let id = |i: usize| format!("{:08}", i + 10_000_000);
    let items: Vec<String> = (0..NOTES).map(|i| item(&format!("new{i}"), &format!("Title {i}"), &id(i))).collect();
    let texts: Vec<(String, String)> = (0..NOTES)
        .map(|i| {
            let link = format!("[Item in Zotero](zotero://select/library/items/{})\n", id(i));
            // Half of them take a new name.
            (format!("References/{}{i}.md", if i % 2 == 0 { "old" } else { "new" }), link)
        })
        .collect();
    let files: Vec<(&str, &str)> = texts.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let mut s = renaming(&items, &files);
    s.choices.rename_to_current_keys = true;
    let before = s.files();
    let plan = s.plan().unwrap();
    s.vault.plain_renames.store(true, std::sync::atomic::Ordering::SeqCst);
    let done = s.apply(&plan).unwrap();
    assert_eq!((done.left.len(), done.backup.renamed.len()), (0, NOTES / 2));
    assert!(s.undo_last().unwrap().skipped.is_empty());
    assert_eq!(s.files(), before);
}
