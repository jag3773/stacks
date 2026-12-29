//! A diagram beside its note: Escape stays in it, and its export menu opens at its own button.

use super::*;
use crate::views::canvas::Tool;

type Cx = gpui::VisualTestContext;

/// A window whose tab shows a diagram over the note it was opened from.
fn over_a_note<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TempDir, Entity<Shell>, Entity<Canvas>, &'a mut Cx, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::write(root.join("Note.md"), "# Dessous\n").unwrap();
    let mut diagram = Diagram::blank();
    diagram.add_shape(diagram::Form::Rect, 200., 200., 200., 100.);
    fs::write(root.join("Plan.svg"), diagram.to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    let canvas = shell.update_in(cx, |s, window, cx| {
        s.load_note(&root.join("Plan.svg"), cx);
        let canvas = s.pane().drawing().cloned().unwrap();
        window.focus(&canvas.focus_handle(cx), cx);
        canvas
    });
    settle(cx);
    (root, shell, canvas, cx, config)
}

#[gpui::test]
fn escape_stays_in_the_diagram(cx: &mut TestAppContext) {
    let (_root, shell, canvas, cx, _config) = over_a_note(cx, "diagram-escape");
    let stays = |cx: &mut Cx| {
        settle(cx);
        shell.update_in(cx, |s, window, cx| {
            assert_eq!(s.pane().drawing(), Some(&canvas), "the tab still shows the diagram");
            assert!(canvas.focus_handle(cx).is_focused(window), "it has the keys");
            assert_eq!(s.pane().editor.read(cx).text(), "# Dessous\n");
        });
    };
    // Nothing to give up, as often as it is pressed.
    cx.simulate_keystrokes("escape escape");
    stays(cx);
    // What it gave up, one at a time, it still does: a text, a selection, a tool, a menu.
    cx.simulate_keystrokes("secondary-a enter");
    cx.simulate_input("mot");
    assert!(canvas.read_with(cx, |c, _| c.label().is_some()));
    cx.simulate_keystrokes("escape");
    assert!(canvas.read_with(cx, |c, _| c.label().is_none() && c.selected_ids().len() == 1));
    cx.simulate_keystrokes("escape");
    assert!(canvas.read_with(cx, |c, _| c.selected_ids().is_empty()));
    cx.simulate_input("r");
    assert!(canvas.read_with(cx, |c, _| c.tool() != Tool::Select));
    cx.simulate_keystrokes("escape");
    assert!(canvas.read_with(cx, |c, _| c.tool() == Tool::Select));
    cx.simulate_input("k");
    assert!(canvas.read_with(cx, |c, _| c.chrome().1));
    cx.simulate_keystrokes("escape");
    assert!(canvas.read_with(cx, |c, _| !c.chrome().1));
    stays(cx);
    cx.simulate_keystrokes("escape");
    stays(cx);
    // The keys are the diagram's still.
    cx.simulate_input("r");
    assert!(canvas.read_with(cx, |c, _| c.tool() != Tool::Select));
    cx.simulate_keystrokes("escape");
    // The help beside it closes with the same key, as elsewhere.
    shell.update_in(cx, |s, window, cx| {
        s.set_help(true, window, cx);
        window.focus(&canvas.focus_handle(cx), cx);
    });
    settle(cx);
    cx.simulate_keystrokes("escape");
    stays(cx);
    assert!(!shell.read_with(cx, |s, _| s.help.open));
}

/// Clicks the export button of the diagram drawn, and gives its place and that of the menu.
fn exported(shell: &Entity<Shell>, cx: &mut Cx) -> (Bounds<Pixels>, Bounds<Pixels>) {
    settle(cx);
    let button = cx.debug_bounds("d-export").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    settle(cx);
    let labels = shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
    assert!(labels.contains(&"Exporter en PNG"), "{labels:?}");
    let menu = cx.debug_bounds("menu").unwrap();
    (button, menu)
}

#[gpui::test]
fn the_export_menu_opens_at_the_button_of_the_diagram(cx: &mut TestAppContext) {
    let (root, shell, canvas, cx, _config) = over_a_note(cx, "diagram-export");
    let near = |cx: &mut Cx, wide: f32, high: f32| {
        let (button, menu) = exported(&shell, cx);
        assert!(
            menu.left() >= px(0.) && menu.right() <= px(wide) && menu.top() >= px(0.) && menu.bottom() <= px(high),
            "{wide}: {menu:?} is out of the window"
        );
        // Under the button, or as near as the window allows.
        assert!(menu.left() <= button.right() && menu.right() >= button.left(), "{wide}: {menu:?} for {button:?}");
        let gap = menu.top() - button.bottom();
        assert!(gap >= px(0.) && gap <= px(12.), "{wide}: {menu:?} for {button:?}");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.menu.is_none()));
        shell.update_in(cx, |_, window, cx| assert!(canvas.focus_handle(cx).is_focused(window)));
        menu
    };
    for wide in [1600., 860., 420., 300.] {
        cx.simulate_resize(size(px(wide), px(720.)));
        let clicked = near(cx, wide, 720.);
        // The shortcut opens the same menu, at the same place.
        cx.simulate_keystrokes("secondary-alt-e");
        settle(cx);
        assert_eq!(cx.debug_bounds("menu"), Some(clicked));
        cx.simulate_keystrokes("escape");
    }
    // In the pane at the right, then in the one at the left, whatever pane has the keys.
    cx.simulate_resize(size(px(1400.), px(800.)));
    fs::write(root.join("Autre.md"), "# Autre\n").unwrap();
    for side in [Side::Right, Side::Left] {
        shell.update_in(cx, |s, window, cx| {
            assert!(s.add_pane(side, window, cx));
            s.open_note(&root.join("Autre.md"), cx);
            window.focus(&s.pane().editor.focus_handle(cx), cx);
        });
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.pane().drawing().is_none()));
        near(cx, 1400., 800.);
        shell.update_in(cx, |s, window, cx| {
            let other = s.panes.iter().position(|pane| pane.drawing().is_none()).unwrap();
            s.focus_pane(other, window, cx);
            s.close_pane(window, cx);
        });
        settle(cx);
    }
}
