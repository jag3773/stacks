//! The Library and the Inbox of the side panel.

use super::*;
use crate::views::library::{ask::Ask, inbox::InboxList};

fn source(root: &Path, name: &str) {
    write(root, &format!("References/{name}.md"), &format!("---\ncitekey: {name}\ntitle: {name}\n---\n"));
}

/// The row offers to make the list when there is none, then opens it; the list has the button that adds a source.
#[gpui::test]
fn the_library_opens_its_list(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-list");
    source(&root, "un");
    source(&root, "deux");
    // Not a source: it has no citekey, and the list leaves it out too.
    write(&root, "References/Idées.md", "# Idées\n");
    cx.simulate_resize(size(px(1360.), px(860.)));
    watch(cx);
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.library.counts.sources), Some(2));
    assert!(cx.debug_bounds("nav-library-count").is_some() && cx.debug_bounds("nav-inbox-count").is_none());
    click("nav-library", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(files(&root).iter().filter(|f| f.extension().is_some_and(|e| e == "base")).count(), 0);
    // From the settings too: the list has a tab of its own.
    shell.update_in(cx, |s, window, cx| s.open_settings(None, window, cx));
    cx.simulate_keystrokes("secondary-shift-y enter");
    settle(cx);
    let list = shell.read_with(cx, |s, _| s.library_list()).expect("the settings name it");
    assert!(list.is_file() && shell.read_with(cx, |s, _| s.dialog.is_none() && s.library_in_sight()));
    assert_eq!(set(&shell, cx).library_base, "Stacks.base");
    settle(cx);
    let lines = shell.read_with(cx, |s, cx| s.pane().list_view().unwrap().read(cx).drawn());
    for name in ["un", "deux"] {
        assert!(lines.iter().any(|line| line.starts_with(name)), "{name} in {lines:?}");
    }
    click("library-add", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_some()));
    cx.simulate_keystrokes("escape");
    // Asked again from a note: the same list, not another.
    shell.update_in(cx, |s, window, cx| s.open(&root.join("References/un.md"), window, cx));
    cx.simulate_keystrokes("secondary-shift-y");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.library_in_sight()));
    // Renamed here: the settings follow it.
    let renamed = root.join("Sources.base");
    fs::rename(&list, &renamed).unwrap();
    shell.update(cx, |s, cx| s.relocate(&list, &renamed, false, cx));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.library_list()), Some(renamed));
    // Any other list has no such button.
    write(&root, "Autre.base", "views:\n  - type: table\n    name: Tout\n");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Autre.base"), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("library-add").is_none());
}

/// What waits is listed, the arrows choose, a key opens; with nothing or no folder, it says so.
#[gpui::test]
fn the_inbox_lists_what_waits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-inbox");
    // Nothing is filed by itself: it would ask the web for these addresses, and answer from a thread of its own.
    settings(&root, r#"{"app": {"automations": false}}"#, cx);
    let list = |cx: &mut Cx| shell.read_with(cx, |s, _| s.dialog_of::<InboxList>());
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    assert!(cx.debug_bounds("inbox-empty").is_some());
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(list(cx).is_none());
    write(&root, "Inbox/a.md", "---\nurl: https://exemple.org/a\n---\n");
    write(&root, "Inbox/b.md", "---\nurl: https://exemple.org/b\n---\n");
    watch(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.library.counts.inbox), Some(2));
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    assert_eq!(list(cx).unwrap().read_with(cx, |list, _| list.items().len()), 2);
    cx.simulate_keystrokes("down secondary-enter");
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("Inbox/b.md")));
    write(&root, ::library::settings::SETTINGS_PATH, r#"{"inboxFolder": "", "app": {"automations": false}}"#);
    watch(cx);
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    assert!(cx.debug_bounds("inbox-no-folder").is_some());
    cx.simulate_keystrokes("enter");
    settle(cx);
    let picked = shell.read_with(cx, |s, _| s.settings.sel.map(|row| row.key()));
    assert_eq!(picked, Some("inbox-folder"), "the setting that names it");
}

/// The watcher may see the new list before the app is told that it is made: it is one file all the same.
#[gpui::test]
fn a_new_list_is_in_the_panel_once(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-once");
    write(&root, "Stacks.base", "views:\n  - type: table\n    name: Tout\n");
    watch(cx);
    let list = root.join("Stacks.base");
    shell.update_in(cx, |s, window, cx| s.show_new_file(list.clone(), window, cx));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.images.iter().filter(|file| **file == list).count()), 1);
}

/// The file of the list has the name of the app: its page and its tab say what it lists. Another list keeps its own.
#[gpui::test]
fn the_library_is_called_so(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-called");
    source(&root, "un");
    source(&root, "deux");
    write(&root, "Autre.base", "views:\n  - type: table\n    name: Tout\n");
    write(&root, "Stacks.base", "views:\n  - type: table\n    name: Tout\n    order: [file.name]\n");
    write(&root, ::library::settings::SETTINGS_PATH, r#"{"libraryBase": "Stacks.base"}"#);
    cx.simulate_resize(size(px(1360.), px(860.)));
    watch(cx);
    let mut called = |name: &str| {
        shell.update_in(cx, |s, window, cx| s.open(&root.join(name), window, cx));
        settle(cx);
        shell.read_with(cx, |s, cx| {
            (s.pane().list_view().unwrap().read(cx).heading().to_string(), s.tab_name(s.active, cx))
        })
    };
    assert_eq!(called("Autre.base"), ("Autre".to_string(), "Autre".to_string()));
    assert_eq!(called("Stacks.base"), ("Bibliothèque".to_string(), "Bibliothèque".to_string()));
    // One reference cannot be merged: the button waits for a second one.
    let lines = shell.read_with(cx, |s, cx| s.pane().list_view().unwrap().read(cx).drawn());
    let row = |name: &str| lines.iter().position(|line| line.starts_with(name)).unwrap();
    let tick = |line: usize, cx: &mut Cx| click(Box::leak(format!("base-check-{line}").into_boxed_str()), cx);
    let asked = |cx: &mut Cx| shell.read_with(cx, |s, _| (s.dialog.is_some(), s.toasts.len()));
    tick(row("un"), cx);
    click("base-act-library-merge", cx);
    assert_eq!(asked(cx), (false, 0));
    tick(row("deux"), cx);
    click("base-act-library-merge", cx);
    assert!(asked(cx).0, "two can");
}
