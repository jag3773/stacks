use super::meanwhile::{list, merge, said};
use super::properties::{Window, open};
use super::*;

fn in_card(w: &mut Window, typed: &str) {
    w.click("property-value-0");
    w.keys("secondary-a");
    w.typed(typed);
}

#[gpui::test]
fn a_property_typed_while_another_program_writes_keeps_both(cx: &mut TestAppContext) {
    let mut w = open(cx, "card-meanwhile", "---\r\nstate: read\r\nyear: 1998\r\n---\r\n# Folio\r\n\r\nend\r\n");
    in_card(&mut w, "seen");
    fs::write(&w.note, "---\r\nstate: read\r\nyear: 1998\r\n---\r\n# Folio\r\n\r\ntheir end\r\n").unwrap();
    w.keys("enter");
    let wanted = "---\r\nstate: seen\r\nyear: 1998\r\n---\r\n# Folio\r\n\r\ntheir end\r\n";
    assert_eq!(w.saved(), wanted);
    w.shell.update_in(w.cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    for _ in 0..3 {
        w.keys("secondary-z");
    }
    let undone = w.saved();
    assert!(undone.contains("state: read\r\n"), "{undone:?}");
}

#[gpui::test]
fn a_property_typed_in_a_note_deleted_meanwhile_is_not_lost(cx: &mut TestAppContext) {
    let mut w = open(cx, "card-deleted", "---\nstate: read\n---\n# Folio\n");
    in_card(&mut w, "seen");
    fs::remove_file(&w.note).unwrap();
    w.keys("enter");
    w.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    w.settle();
    let on_disk = fs::read_to_string(&w.note).unwrap_or_default();
    let shown = w.text();
    assert!(
        on_disk.contains("state: seen") || shown.contains("state: seen"),
        "{on_disk:?} {shown:?} {:?}",
        said(&mut w)
    );
}

#[gpui::test]
fn a_cell_of_the_note_shown_beside_goes_through_its_pane(cx: &mut TestAppContext) {
    let mut w = open(cx, "cell-beside", "---\nstate: read\n---\n# Folio\n");
    list(&mut w);
    let note = w.note.clone();
    w.shell.update_in(w.cx, |s, window, cx| s.open_aside(&note, window, cx));
    w.settle();
    let panes = w.shell.read_with(w.cx, |s, _| s.panes.iter().filter(|p| p.path.as_ref() == Some(&note)).count());
    assert_eq!(panes, 1, "a note has one editor");
    let end = w.text().len();
    let editor = w.shell.read_with(w.cx, |s, _| s.pane().editor.clone());
    editor.update_in(w.cx, |e, window, cx| {
        window.focus(&e.focus_handle(cx), cx);
        e.jump(end, false, cx);
    });
    w.typed("café");
    let at = w.shell.read_with(w.cx, |s, _| s.panes.iter().position(|p| p.list_view().is_some()).unwrap());
    w.shell.update_in(w.cx, |s, window, cx| s.focus_pane(at, window, cx));
    w.settle();
    w.keys("end right f2 secondary-a");
    w.typed("seen");
    w.keys("enter");
    let wanted = "---\nstate: seen\n---\n# Folio\ncafé";
    assert_eq!(fs::read_to_string(&note).unwrap(), wanted);
    assert_eq!(editor.read_with(w.cx, |e, _| e.text().to_string()), wanted);
    let at = w.shell.read_with(w.cx, |s, _| s.pane_showing(&note).unwrap());
    w.shell.update_in(w.cx, |s, window, cx| s.focus_pane(at, window, cx));
    w.settle();
    w.keys("secondary-z");
    assert_eq!(editor.read_with(w.cx, |e, _| e.text().to_string()), wanted.replace("seen", "read"));
}

#[gpui::test]
fn what_leaves_the_trash_replaces_nothing(cx: &mut TestAppContext) {
    let mut w = open(cx, "trash-taken", "# Folio\r\n\r\nthrown\r\n");
    let (root, note) = (w.root.to_path_buf(), w.note.clone());
    w.shell.update(w.cx, |s, cx| s.trash(&root, &note, cx));
    w.settle();
    assert!(!note.exists());
    fs::write(&note, "another one").unwrap();
    w.cx.dispatch_action(crate::actions::RestoreTrash);
    w.settle();
    w.keys("enter");
    assert_eq!(fs::read_to_string(&note).unwrap(), "another one");
    let back: Vec<_> = fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).collect();
    let kept = back.iter().filter(|p| fs::read(p).is_ok_and(|b| b == "# Folio\r\n\r\nthrown\r\n".as_bytes())).count();
    assert_eq!(kept, 1, "{back:?}");
}

#[gpui::test]
fn none_of_it_writes_under_dot_obsidian(cx: &mut TestAppContext) {
    let mut w = open(cx, "meanwhile-obsidian", "---\nstate: read\n---\n# Folio\n\n[[Annex]]\n\nend\n");
    let hidden = w.root.join(".obsidian");
    fs::create_dir_all(hidden.join("plugins")).unwrap();
    for (name, text) in [("app.json", "{}"), ("workspace.json", "[[Folio]]"), ("plugins/Folio.md", "[[Folio]]")] {
        fs::write(hidden.join(name), text).unwrap();
    }
    let state = |dir: &Path| {
        let mut found = Vec::new();
        let mut dirs = vec![dir.to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).unwrap().flatten() {
                let (path, meta) = (entry.path(), entry.metadata().unwrap());
                if meta.is_dir() {
                    dirs.push(path.clone())
                }
                found.push((path.clone(), fs::read(&path).ok(), meta.modified().unwrap()));
            }
        }
        found.sort();
        found
    };
    let before = state(&hidden);
    in_card(&mut w, "seen");
    w.keys("enter");
    w.saved();
    let at = w.text().find("end").unwrap();
    w.shell.update(w.cx, |s, cx| s.pane().editor.clone().update(cx, |e, cx| e.jump(at, false, cx)));
    w.cx.dispatch_action(crate::actions::SplitNote);
    w.keys("secondary-a");
    w.typed("Tail");
    w.keys("enter");
    merge(&mut w, "andy");
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    let (root, note) = (w.root.to_path_buf(), w.root.join("Tail.md"));
    w.shell.update(w.cx, |s, cx| s.trash(&root, &note, cx));
    w.cx.dispatch_action(crate::actions::RestoreTrash);
    w.settle();
    w.keys("enter");
    list(&mut w);
    w.keys("end right f2 secondary-a");
    w.typed("done");
    w.keys("enter");
    w.saved();
    assert!(note.exists() && fs::read_to_string(note).unwrap().contains("state: done"));
    assert_eq!(state(&hidden), before);
}

#[cfg(unix)]
#[gpui::test]
fn a_read_only_folder_refuses_and_loses_nothing(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let mut w = open(cx, "locked-dir", "---\nstate: read\n---\n# Folio\n\nend\n");
    list(&mut w);
    let (root, note) = (w.root.to_path_buf(), w.note.clone());
    let allow = |mode| fs::set_permissions(&root, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o555);
    if fs::write(root.join("probe"), "").is_ok() {
        allow(0o755);
        return eprintln!("permissions are not enforced here (root?): skipped");
    }
    let files = [note.clone(), root.join("Annex.md"), root.join("Andy Clark.md")];
    let state = || files.iter().map(|p| fs::read_to_string(p).unwrap()).collect::<Vec<_>>();
    let before = state();
    w.keys("home down right f2 secondary-a");
    w.typed("seen");
    w.keys("enter");
    assert!(said(&mut w).iter().any(|text| text.contains("Not rewritten \"Annex\"")), "{:?}", said(&mut w));
    w.shell.update_in(w.cx, |s, window, cx| s.open(&note, window, cx));
    w.settle();
    merge(&mut w, "andy");
    assert!(said(&mut w).iter().any(|text| text.contains("Not merged")), "{:?}", said(&mut w));
    let at = w.text().find("end").unwrap();
    w.shell.update(w.cx, |s, cx| s.pane().editor.clone().update(cx, |e, cx| e.jump(at, false, cx)));
    w.cx.dispatch_action(crate::actions::SplitNote);
    w.keys("secondary-a");
    w.typed("Tail");
    w.keys("enter");
    assert!(said(&mut w).iter().any(|text| text.contains("Note not created")), "{:?}", said(&mut w));
    assert!(w.text().ends_with("end\n") && !root.join("Tail.md").exists());
    in_card(&mut w, "café");
    w.keys("enter");
    w.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    w.settle();
    assert_eq!(state(), before);
    assert!(w.text().contains("state: café"), "what is typed stays on screen: {:?}", said(&mut w));
    allow(0o755);
    w.shell.update(w.cx, |s, cx| s.flush(cx));
    assert!(fs::read_to_string(&note).unwrap().contains("state: café"));
}

#[gpui::test]
fn escape_leaves_each_new_window_and_gives_the_keys_back_to_the_note(cx: &mut TestAppContext) {
    for vim in ["", "on"] {
        let mut w = open(cx, &format!("escape-{vim}"), "# Folio\n\n[[Annex]]\n\nend\n");
        w.shell.update_in(w.cx, |s, window, cx| {
            s.set_prefs(|p| p.vim = vim.into(), window, cx);
            window.focus(&s.pane().editor.focus_handle(cx), cx);
        });
        w.settle();
        let before = w.text();
        let at = before.find("Annex").unwrap();
        w.shell.update(w.cx, |s, cx| s.pane().editor.clone().update(cx, |e, cx| e.jump(at, false, cx)));
        let ways: [(&str, Box<dyn gpui::Action>); 6] = [
            ("split", Box::new(crate::actions::SplitNote)),
            ("merge", Box::new(crate::actions::MergeNote)),
            ("save layout", Box::new(crate::actions::SaveLayout)),
            ("preview", Box::new(crate::actions::PreviewLink)),
            ("layouts", Box::new(crate::actions::Layouts)),
            ("trash", Box::new(crate::actions::RestoreTrash)),
        ];
        fs::create_dir_all(w.root.join(".trash")).unwrap();
        fs::write(w.root.join(".trash/Thrown.md"), "x").unwrap();
        for (name, action) in ways {
            w.shell.update_in(w.cx, |_, window, cx| window.dispatch_action(action, cx));
            w.settle();
            w.keys("escape");
            let (open, held) = w.shell.update_in(w.cx, |s, window, cx| {
                (s.palette.is_some(), s.pane().editor.focus_handle(cx).is_focused(window))
            });
            assert!(!open && held, "{name}, vim {vim:?}: open {open}, keys in the note {held}");
            assert_eq!(w.text(), before, "{name}");
        }
        assert!(!w.root.join("Folio.md").with_file_name("Thrown.md").exists());
        if vim == "on" {
            w.keys("i");
        }
        w.typed("z");
        assert_eq!(w.text().len(), before.len() + 1, "vim {vim:?}");
    }
}

#[gpui::test]
fn a_prompt_left_over_a_list_leaves_the_list_there(cx: &mut TestAppContext) {
    let mut w = open(cx, "escape-list", "# Folio\n");
    fs::create_dir_all(w.root.join(".trash")).unwrap();
    fs::write(w.root.join(".trash/Thrown.md"), "x").unwrap();
    list(&mut w);
    let ways: [(&str, Box<dyn gpui::Action>); 5] = [
        ("save layout", Box::new(crate::actions::SaveLayout)),
        ("trash", Box::new(crate::actions::RestoreTrash)),
        ("palette", Box::new(crate::actions::OpenPalette)),
        ("layouts", Box::new(crate::actions::Layouts)),
        ("help", Box::new(crate::actions::ToggleHelp)),
    ];
    let before = w.text();
    for (name, action) in ways {
        w.shell.update_in(w.cx, |_, window, cx| window.dispatch_action(action, cx));
        w.settle();
        w.keys("escape");
        w.typed("z");
        w.keys("escape");
        assert_eq!(w.text(), before, "{name}: the letter went to the note under the list");
        assert!(w.cx.debug_bounds("base").is_some(), "{name}: the list is gone");
    }
}

#[gpui::test]
fn the_keys_work_over_a_base_that_cannot_be_read(cx: &mut TestAppContext) {
    let mut w = open(cx, "keys-broken", "# Folio\n");
    fs::write(w.root.join("Broken.base"), "views: [").unwrap();
    let file = w.root.join("Broken.base");
    w.shell.update_in(w.cx, |s, window, cx| s.open_from_nav(&file, window, cx));
    w.settle();
    assert!(w.cx.debug_bounds("base-problem").is_some());
    assert!(w.cx.debug_bounds("base-count").is_none(), "no count of notes nobody could read");
    w.keys("secondary-p");
    assert!(w.shell.read_with(w.cx, |s, _| s.palette.is_some()));
    w.keys("escape");
    w.keys("secondary-p");
    assert!(w.shell.read_with(w.cx, |s, _| s.palette.is_some()));
}
