//! The library from the keys alone: every command is in the palette and the help, Escape leaves what it opened, and the
//! keys come back to the note.

use super::*;
use command_table::specs;

/// Two commands on one key in one place: the second is never reached.
#[test]
fn no_two_commands_share_a_key() {
    let mut taken = std::collections::BTreeMap::new();
    for bind in command_table::bindings() {
        let place = (bind.keys.replace("secondary", "ctrl"), bind.context);
        if let Some(other) = taken.insert(place, bind.action).filter(|other| *other != bind.action) {
            panic!("{} in {:?}: {other} and {}", bind.keys, bind.context, bind.action);
        }
    }
}

/// The commands of the library, by the label the palette shows.
fn ours() -> Vec<(&'static str, &'static str)> {
    let specs = specs().into_iter().filter(|spec| spec.group == Some(logic::commands::Group::Library));
    specs.map(|spec| (spec.action, spec.label.unwrap_or_else(|| panic!("{} has no label", spec.action)))).collect()
}

#[gpui::test]
fn escape_leaves_what_a_command_opened(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "keyboard-all");
    for name in ["un", "deux"] {
        let note = format!("---\ncitekey: {name}\ntitle: Ports\nyear: 2020\nauthors: [Quist]\n---\nTexte.\n");
        write(&root, &format!("References/{name}.md"), &note);
    }
    write(&root, "References/trois.md", "---\ncitekey: trois\nattachments: '[[perdu.pdf]]'\n---\n");
    write(&root, "References/attachments/trois.pdf", "%PDF-1.4");
    watch(cx);
    let note = root.join("References/un.md");
    let mut opened = Vec::new();
    // A new citekey is another name for the note, and opens nothing.
    for (action, label) in ours().into_iter().filter(|(action, _)| !action.ends_with("NewCitekey")) {
        shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.pane().path == Some(note.clone())), "before {action}");
        command(label, cx);
        until(action, cx, |cx| shell.read_with(cx, |s, _| !s.library_may_rename() || s.dialog.is_some()));
        settle(cx);
        if shell.read_with(cx, |s, _| s.dialog.is_none()) {
            continue;
        }
        opened.push(action);
        for _ in 0..3 {
            cx.simulate_keystrokes("escape");
            settle(cx);
        }
        assert!(shell.read_with(cx, |s, _| s.dialog.is_none()), "{action} stays");
        let focused =
            shell.update_in(cx, |s, window, cx| s.pane().editor.focus_handle(cx).contains_focused(window, cx));
        assert!(focused, "{action}: the keys did not come back");
    }
    assert!(opened.len() > 8, "{opened:?}");
}

/// In a low window most of the form is under its edge: Tab brings what it reaches in sight, both ways.
#[gpui::test]
fn tab_shows_what_it_reaches(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "keyboard-tab");
    cx.simulate_resize(size(px(700.), px(420.)));
    shell.update_in(cx, |s, window, cx| s.import_sources(false, window, cx));
    settle(cx);
    let seen = |id: &'static str, cx: &mut Cx| {
        let (of, body) = (cx.debug_bounds(id).unwrap(), cx.debug_bounds("dialog-body").unwrap());
        of.top() >= body.top() && of.bottom() <= body.bottom()
    };
    let last = "import-wins";
    assert!(!seen(last, cx), "the window is too high for this test");
    let mut round = 0;
    for key in ["tab", "shift-tab"] {
        let id = if key == "tab" { last } else { "import-field" };
        while !seen(id, cx) {
            cx.simulate_keystrokes(key);
            settle(cx);
            round += 1;
            assert!(round < 80, "{key} never shows {id}");
        }
    }
}
