//! Named layouts: kept, brought back, replaced, deleted.

use super::*;

fn names(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |s, _| s.layouts().into_iter().map(|named| named.name).collect())
}

fn save(cx: &mut gpui::VisualTestContext, name: &str) {
    cx.dispatch_action(crate::actions::SaveLayout);
    cx.simulate_input(name);
    cx.simulate_keystrokes("enter");
    settle(cx);
}

#[gpui::test]
fn a_layout_is_kept_brought_back_and_deleted(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "layouts");
    for name in ["A", "B", "C"] {
        fs::write(root.join(format!("{name}.md")), format!("# {name}\n")).unwrap();
    }
    cx.simulate_resize(size(px(1400.), px(900.)));
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("A.md"), window, cx);
        s.open_aside(&root.join("B.md"), window, cx);
    });
    let before = shell.read_with(cx, |s, _| (s.panes_state(), s.nav.line()));
    save(cx, "Reading");
    shell.update_in(cx, |s, window, cx| {
        s.close_all_files(window, cx);
        s.open(&root.join("C.md"), window, cx);
    });
    save(cx, "One");
    assert_eq!(names(&shell, cx), ["Reading", "One"]);

    // What is being typed is saved before the tabs go.
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.insert_filled("typed ", 6, cx)));
    let recent = shell.read_with(cx, |s, _| s.recent.clone());
    cx.dispatch_action(crate::actions::Layouts);
    cx.simulate_input("read");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(fs::read_to_string(root.join("C.md")).unwrap().contains("typed "));
    let after = shell.read_with(cx, |s, _| (s.panes_state(), s.nav.line()));
    assert_eq!(after, before);
    assert_eq!(shell.read_with(cx, |s, _| s.recent.clone()), recent);

    // A note that is renamed keeps its place in the layouts; one that is gone is left out.
    shell.update(cx, |s, cx| s.move_layouts(&root.join("C.md"), &root.join("D.md"), cx));
    fs::rename(root.join("C.md"), root.join("D.md")).unwrap();
    fs::remove_file(root.join("B.md")).unwrap();
    cx.dispatch_action(crate::actions::Layouts);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("D.md")));

    // The same name takes the new layout; Shift+Delete takes one off the list, which stays open.
    save(cx, "reading");
    assert_eq!(names(&shell, cx), ["reading", "One"]);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "Disposition remplacée")));
    cx.dispatch_action(crate::actions::Layouts);
    cx.simulate_keystrokes("shift-delete");
    settle(cx);
    assert_eq!(names(&shell, cx), ["One"]);
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
}
