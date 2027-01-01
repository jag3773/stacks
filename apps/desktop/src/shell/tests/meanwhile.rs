use super::properties::{Window, open};
use super::*;
use crate::views::base::ListView;

const BASE: &str = "views:\n  - name: All\n    order: [file.name, state]\n";

pub(super) fn list(window: &mut Window) -> Entity<ListView> {
    let file = window.root.join("B.base");
    fs::write(&file, BASE).unwrap();
    window.shell.update(window.cx, |s, cx| s.rescan(cx));
    window.settle();
    window.shell.update_in(window.cx, |s, w, cx| s.open_from_nav(&file, w, cx));
    window.settle();
    window.shell.read_with(window.cx, |s, _| s.pane().list_view().cloned().expect("a list"))
}

pub(super) fn said(w: &mut Window) -> Vec<String> {
    w.shell.read_with(w.cx, |s, _| s.toasts.iter().map(|t| t.text.to_string()).collect())
}

fn cell(cx: &mut TestAppContext, name: &str, text: &[u8], now: Option<&[u8]>, typed: &str) -> (Vec<u8>, Vec<String>) {
    let mut w = open(cx, name, "# Folio\n");
    let note = w.root.join("X.md");
    fs::write(&note, text).unwrap();
    let list = list(&mut w);
    w.keys("end right f2");
    if let Some(now) = now {
        if now.is_empty() { fs::remove_file(&note).unwrap() } else { fs::write(&note, now).unwrap() }
    }
    w.keys("secondary-a");
    w.typed(typed);
    w.keys("enter");
    w.settle();
    println!("{:?}", list.read_with(w.cx, |list, _| list.drawn()));
    (fs::read(&note).unwrap_or_default(), said(&mut w))
}

#[gpui::test]
fn a_cell_changes_its_property_alone(cx: &mut TestAppContext) {
    for (n, (text, wanted)) in [
        ("---\r\nstate: read\r\nb: 1  \r\n---\r\nx\r\n", "---\r\nstate: seen\r\nb: 1  \r\n---\r\nx\r\n"),
        ("\u{feff}---\nstate: read\n---\nx", "\u{feff}---\nstate: seen\n---\nx"),
        ("---\nState: read # here\n---\nx", "---\nState: read # here\n---\nx"),
        ("x\r\ny\r\n", "---\r\nstate: seen\r\n---\r\nx\r\ny\r\n"),
        ("---\nstate: read\n\nx\n", "---\nstate: read\n\nx\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let (now, said) = cell(cx, &format!("cell-{n}"), text.as_bytes(), None, "seen");
        assert_eq!(String::from_utf8(now).unwrap(), wanted, "{text:?} {said:?}");
    }
}

#[gpui::test]
fn a_note_that_is_not_text_keeps_its_bytes(cx: &mut TestAppContext) {
    let latin = b"---\nstate: \xe9\n---\n";
    let (now, said) = cell(cx, "cell-latin", latin, None, "seen");
    assert_eq!(now, latin);
    assert!(said.iter().any(|text| text.contains("Not rewritten \"X\"")), "{said:?}");
}

#[gpui::test]
fn a_note_deleted_while_its_cell_is_typed_in_does_not_come_back(cx: &mut TestAppContext) {
    let (now, said) = cell(cx, "cell-deleted", b"---\nstate: read\n---\n", Some(b""), "seen");
    assert!(now.is_empty(), "{now:?}");
    assert!(said.iter().any(|text| text.contains("Not rewritten \"X\"")), "{said:?}");
}

#[gpui::test]
fn what_another_program_put_in_the_cell_is_not_written_over(cx: &mut TestAppContext) {
    let theirs = "---\nstate: [read, café]\n---\nother\n";
    let (now, said) = cell(cx, "cell-changed", b"---\nstate: [read]\n---\n", Some(theirs.as_bytes()), "read, seen");
    assert_eq!(String::from_utf8(now).unwrap(), theirs);
    assert!(said.iter().any(|text| text.contains("Not rewritten \"X\"")), "{said:?}");
}

#[gpui::test]
fn a_part_split_off_keeps_the_line_ends_of_the_note(cx: &mut TestAppContext) {
    let mut w = open(cx, "split-crlf", "# Folio\r\n\r\none\r\n\r\ntwo\r\nthree\r\n");
    let at = w.text().find("two").unwrap();
    w.shell.update(w.cx, |s, cx| s.pane().editor.clone().update(cx, |e, cx| e.jump(at, false, cx)));
    w.cx.dispatch_action(crate::actions::SplitNote);
    w.keys("secondary-a");
    w.typed("Sequel");
    w.keys("enter");
    w.settle();
    assert_eq!(fs::read_to_string(w.root.join("Sequel.md")).unwrap(), "# Sequel\r\n\r\ntwo\r\nthree\r\n");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "# Folio\r\n\r\none\r\n\r\n[[Sequel]]\r\n");
}

#[gpui::test]
fn a_split_never_replaces_a_note_the_app_does_not_know_yet(cx: &mut TestAppContext) {
    let mut w = open(cx, "split-taken", "# Folio\n\none\n");
    let at = w.text().find("one").unwrap();
    w.shell.update(w.cx, |s, cx| s.pane().editor.clone().update(cx, |e, cx| e.jump(at, false, cx)));
    fs::write(w.root.join("sequel.md"), "theirs").unwrap();
    w.cx.dispatch_action(crate::actions::SplitNote);
    w.keys("secondary-a");
    w.typed("Sequel");
    w.keys("enter");
    assert_eq!(fs::read_to_string(w.root.join("sequel.md")).unwrap(), "theirs");
    let names = fs::read_dir(&w.root).unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap());
    assert_eq!(names.filter(|name| name.to_lowercase() == "sequel.md").collect::<Vec<_>>(), ["sequel.md"]);
    assert_eq!(w.saved(), "# Folio\n\none\n");
}

pub(super) fn merge(w: &mut Window, into: &str) {
    w.cx.dispatch_action(crate::actions::MergeNote);
    w.typed(into);
    w.keys("enter");
    w.settle();
}

#[gpui::test]
fn a_merge_carries_what_was_typed_a_moment_ago_and_undoing_it_loses_no_word(cx: &mut TestAppContext) {
    let mut w = open(cx, "merge-typed", "# Folio\n");
    let end = w.text().len();
    w.shell.update_in(w.cx, |s, window, cx| {
        let editor = s.pane().editor.clone();
        window.focus(&editor.focus_handle(cx), cx);
        editor.update(cx, |e, cx| e.jump(end, false, cx));
    });
    w.typed("café");
    merge(&mut w, "andy");
    let merged = "# Andy Clark\n\n# Folio\ncafé\n";
    assert_eq!(fs::read_to_string(w.root.join("Andy Clark.md")).unwrap(), merged);
    let end = w.text().len();
    w.shell.update_in(w.cx, |s, window, cx| {
        let editor = s.pane().editor.clone();
        window.focus(&editor.focus_handle(cx), cx);
        editor.update(cx, |e, cx| e.jump(end, false, cx));
    });
    w.typed("naïve");
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "# Folio\ncafé");
    assert_eq!(fs::read_to_string(w.root.join("Andy Clark.md")).unwrap(), format!("{merged}naïve"));
    assert!(said(&mut w).iter().any(|text| text.contains("left as it is")), "{:?}", said(&mut w));
}

#[gpui::test]
fn a_note_is_not_merged_into_one_that_cannot_be_read(cx: &mut TestAppContext) {
    let mut w = open(cx, "merge-latin", "# Folio\n");
    let latin = b"caf\xe9\n";
    fs::write(w.root.join("Andy Clark.md"), latin).unwrap();
    merge(&mut w, "andy");
    assert_eq!(fs::read(w.root.join("Andy Clark.md")).unwrap(), latin);
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "# Folio\n");
    assert!(said(&mut w).iter().any(|text| text.contains("Not merged")), "{:?}", said(&mut w));
}

#[gpui::test]
fn a_merge_whose_name_was_taken_since_is_undone_later(cx: &mut TestAppContext) {
    let mut w = open(cx, "merge-taken", "# Folio\n");
    merge(&mut w, "andy");
    fs::write(&w.note, "another one").unwrap();
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "another one");
    assert_eq!(fs::read_to_string(w.root.join("Andy Clark.md")).unwrap(), "# Andy Clark\n\n# Folio\n");
    fs::remove_file(&w.note).unwrap();
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "# Folio\n");
    assert_eq!(fs::read_to_string(w.root.join("Andy Clark.md")).unwrap(), "# Andy Clark\n");
}

#[gpui::test]
fn a_note_vim_cannot_save_stays_open(cx: &mut TestAppContext) {
    let mut w = open(cx, "wq-latin", "# Folio\n");
    w.shell.update_in(w.cx, |s, window, cx| {
        s.set_prefs(|p| p.vim = "on".into(), window, cx);
        window.focus(&s.pane().editor.focus_handle(cx), cx);
    });
    w.settle();
    w.keys("o");
    w.typed("café");
    let latin = b"caf\xe9\n";
    fs::write(&w.note, latin).unwrap();
    for command in [":w", ":wq", ":q"] {
        w.keys("escape");
        w.typed(command);
        w.keys("enter");
        assert_eq!(fs::read(&w.note).unwrap(), latin, "{command}");
        assert_eq!(w.text(), "# Folio\n\ncafé", "{command}");
    }
    assert!(said(&mut w).iter().any(|text| text.contains("Not saved")), "{:?}", said(&mut w));
}

#[gpui::test]
fn a_merge_is_undone_in_its_own_vault_only(cx: &mut TestAppContext) {
    let mut w = open(cx, "merge-vaults", "# Folio\n");
    let other = w.root.with_file_name(format!("{}-other", w.root.file_name().unwrap().to_string_lossy()));
    let _ = fs::remove_dir_all(&other);
    fs::create_dir_all(other.join(".trash")).unwrap();
    fs::write(other.join(".trash/Folio.md"), "thrown away on purpose").unwrap();
    merge(&mut w, "andy");
    w.shell.update_in(w.cx, |s, window, cx| s.switch_to(other.clone(), window, cx));
    w.settle();
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    assert!(!other.join("Folio.md").exists() && other.join(".trash/Folio.md").exists());
    let back = w.root.to_path_buf();
    w.shell.update_in(w.cx, |s, window, cx| s.switch_to(back, window, cx));
    w.settle();
    let second = w.root.join("Annex.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&second, window, cx));
    w.settle();
    w.cx.dispatch_action(crate::actions::MergeNote);
    w.typed("andy");
    let palette = w.shell.read_with(w.cx, |s, _| s.palette.clone().unwrap());
    w.cx.update(|_, cx| palette.update(cx, |_, cx| cx.emit(PaletteEvent::Submit(String::new()))));
    fs::write(other.join(".trash/Annex.md"), "thrown away on purpose").unwrap();
    w.shell.update_in(w.cx, |s, window, cx| s.switch_to(other.clone(), window, cx));
    w.settle();
    w.cx.dispatch_action(crate::actions::UndoMerge);
    w.settle();
    assert!(!other.join("Annex.md").exists(), "{:?}", said(&mut w));
    fs::remove_dir_all(&other).unwrap();
}
