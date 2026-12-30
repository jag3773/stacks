//! What only a Mac does with the keys: its Delete key, the characters typed with Option, and the keys that every Mac
//! app or the system itself already uses. Its menu bar is in `mac_menus.rs`.

use super::*;

pub(super) type Cx = gpui::VisualTestContext;

pub(super) fn open(shell: &Entity<Shell>, cx: &mut Cx, path: &Path) {
    shell.update_in(cx, |s, window, cx| {
        s.rescan(cx);
        s.open(path, window, cx);
    });
    settle(cx);
}

pub(super) fn note(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
}

/// The key named Delete on a Mac sends "backspace": what the menus call Delete answers to it.
#[gpui::test]
fn the_delete_key_of_a_mac_removes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-delete");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    fs::write(root.join("Projet.md"), "---\nkanban: true\n---\n# Projet\n\n## C0\n- [ ] A\n- [ ] B\n").unwrap();
    open(&shell, cx, &root.join("Projet.md"));
    // The board: a card; while one is written, the key erases a letter.
    let cards = |cx: &mut Cx| {
        let text = note(&shell, cx);
        kanban::columns(&text)[0].cards.iter().map(|c| c.text.to_string()).collect::<Vec<_>>()
    };
    cx.simulate_keystrokes("down enter");
    cx.simulate_input("xy");
    cx.simulate_keystrokes("backspace enter");
    assert_eq!(cards(cx), ["Ax", "B"]);
    cx.simulate_keystrokes("backspace");
    assert_eq!(cards(cx), ["B"]);
    // The tree: Cmd+Delete, as in the Finder; the bare key does nothing.
    cx.simulate_keystrokes("secondary-e");
    shell.update(cx, |s, cx| {
        s.nav.set_sel(Some(root.join("Alpha.md")));
        cx.notify();
    });
    settle(cx);
    cx.simulate_keystrokes("backspace");
    assert!(root.join("Alpha.md").exists());
    cx.simulate_keystrokes("cmd-backspace");
    assert!(!root.join("Alpha.md").exists());
    // The menus and the lists say the key that works.
    for (action, wanted) in [
        (&nav::Trash as &dyn gpui::Action, "cmd-backspace"),
        (&kanban::CardRemove, "backspace"),
        (&palette::RemoveChoice, "shift-backspace"),
        (&crate::views::properties::Remove, "backspace"),
    ] {
        assert_eq!(cx.update(|_, cx| keys::of(cx, action)), keys::show(wanted), "{}", action.name());
    }
}

/// In a table, Cmd with that key removes the selected rows, and the menus say so; in a cell being written it erases back
/// to the start of the text, as in every field.
#[gpui::test]
fn command_delete_removes_the_rows_of_a_table(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-rows");
    fs::write(root.join("t.csv"), "a,b\n1,2\n3,4\n").unwrap();
    open(&shell, cx, &root.join("t.csv"));
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().expect("the table is shown"));
    shell.update_in(cx, |s, window, cx| window.focus(&s.shown_sheet().unwrap().focus_handle(cx), cx));
    settle(cx);
    let table = |cx: &mut Cx| {
        sheet.read_with(cx, |s, _| (0..s.table().rows()).map(|r| s.table().row(r).join("|")).collect::<Vec<_>>())
    };
    cx.simulate_keystrokes("down f2 cmd-backspace");
    cx.simulate_input("x");
    cx.simulate_keystrokes("enter");
    assert_eq!(table(cx), ["a|b", "x|2", "3|4"]);
    cx.simulate_keystrokes("up cmd-backspace");
    assert_eq!(table(cx), ["a|b", "3|4"]);
    assert_eq!(cx.update(|_, cx| keys::of(cx, &crate::views::sheet::DeleteRows)), keys::show("cmd-backspace"));
}

/// Option types characters: a shortcut on it lets the key through when it has nothing to do.
#[gpui::test]
fn option_types_its_characters(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-option");
    fs::write(root.join("Alpha.md"), "").unwrap();
    fs::write(root.join("t.csv"), "a,b\n1,2\n").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    cx.simulate_keystrokes("alt-c->ç alt-w->∑ alt-r->® alt-=->≠");
    assert_eq!(note(&shell, cx), "ç∑®≠");
    // In a table of the note, Option+= writes the total; in its header, it is a character again.
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load("| a |\n|---|\n| 1 |\n|  |\n".into(), 20, cx)));
    settle(cx);
    cx.simulate_keystrokes("alt-=->≠");
    assert!(note(&shell, cx).contains("=sum(above)"), "{}", note(&shell, cx));
    // A cell being written takes ≥ and ≤; a cell only selected gets another width.
    open(&shell, cx, &root.join("t.csv"));
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().expect("the table is shown"));
    shell.update_in(cx, |s, window, cx| window.focus(&s.shown_sheet().unwrap().focus_handle(cx), cx));
    settle(cx);
    cx.simulate_keystrokes("f2 alt-.->≥ alt-,->≤ enter");
    assert_eq!(sheet.read_with(cx, |s, _| s.table().row(0).join("|")), "a≥≤|b");
}

/// Text fields and notes: Cmd+arrows go to the ends of the line, Cmd+Delete erases back to its start.
#[gpui::test]
fn command_moves_and_erases_by_line(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-line");
    fs::write(root.join("Alpha.md"), "un\ndeux trois").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    cx.simulate_keystrokes("cmd-down alt-left cmd-backspace");
    assert_eq!(note(&shell, cx), "un\ntrois");
    let typed = |cx: &mut Cx| {
        cx.simulate_keystrokes("secondary-a secondary-c end");
        cx.read_from_clipboard().and_then(|c| c.text()).unwrap()
    };
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("deux trois");
    cx.simulate_keystrokes("cmd-left");
    cx.simulate_input("un ");
    cx.simulate_keystrokes("cmd-right");
    cx.simulate_input(" fin");
    assert_eq!(typed(cx), "un deux trois fin");
    cx.simulate_keystrokes("alt-left cmd-backspace");
    assert_eq!(typed(cx), "fin");
    cx.simulate_keystrokes("cmd-shift-left");
    cx.simulate_input("x");
    assert_eq!(typed(cx), "x");
}

/// Cmd+G is the next match of every Mac app: in the search bar only, the graph keeps it elsewhere.
#[gpui::test]
fn command_g_goes_to_the_next_match(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "mac-next-match");
    fs::write(root.join("Alpha.md"), "mot mot mot").unwrap();
    open(&shell, cx, &root.join("Alpha.md"));
    let at = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).finding(cx).map(|(_, at, _)| at));
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("mot");
    let first = at(cx).unwrap();
    cx.simulate_keystrokes("cmd-g");
    assert_eq!(at(cx), Some(first + 1));
    cx.simulate_keystrokes("cmd-shift-g");
    assert_eq!(at(cx), Some(first));
    cx.simulate_keystrokes("escape cmd-g");
    assert!(shell.read_with(cx, |s, _| s.tool_shown(nav::Mode::Graph)));
}

/// No command depends on a key that macOS takes: each has none, or one that reaches the app.
#[test]
fn no_command_depends_on_a_key_the_system_keeps() {
    let mut given: std::collections::BTreeMap<_, Vec<String>> = Default::default();
    defaults().into_iter().for_each(|bind| given.entry(bind.action).or_default().push(bind.keys));
    let lost: Vec<_> = given.iter().filter(|(_, keys)| keys.iter().all(|keys| keys::system(keys))).collect();
    assert!(lost.is_empty(), "{lost:?}");
    let first: Vec<_> = given.iter().filter(|(_, keys)| keys::system(&keys[0])).collect();
    assert!(first.is_empty(), "a key that the system keeps is the one shown: {first:?}");
    assert!(given.values().flatten().all(|keys| keys != "secondary-m"), "Cmd+M puts the window in the Dock");
}
