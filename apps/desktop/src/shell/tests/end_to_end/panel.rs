use super::*;
use platform::config;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    cx.executor().advance_clock(SAVED);
    cx.simulate_keystrokes("secondary-e up");
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Tree, Panel::Split));
    assert_eq!(text(cx), "# Courses\n\n- lait #maison\n[[Test]]");
    assert!(shell.read_with(cx, |s, _| !s.pane().preview && s.recent[0] == root.join("Idées.md")));
    cx.simulate_keystrokes("up right down");
    let open = |s: &mut Shell| {
        s.fold_all();
        s.nav.open().len()
    };
    assert_eq!(shell.update(cx, |s, _| (open(s), open(s))), (0, 1));
    assert_eq!(text(cx), "# Plan\n\n[[Courses]]\n");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| !s.pane().preview && s.recent[0] == root.join("Projets/Plan.md")));
    assert!(cx.update(|window, cx| shell.read(cx).pane().editor.focus_handle(cx).is_focused(window)));

    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("# Sous");
    cx.executor().advance_clock(SAVED);
    cx.run_until_parked();
    assert!(root.join("Projets/Sous.md").is_file());

    let drag = |cx: &mut gpui::VisualTestContext, from: f32, to: f32| {
        let at = |x: f32| point(px(x), px(300.));
        cx.simulate_mouse_down(at(from), MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(at(to), MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(at(to), MouseButton::Left, gpui::Modifiers::none());
    };
    drag(cx, 242., 410.);
    assert_eq!(config::load(config::File::Layout), "tree split 410 0\n");
    drag(cx, 414., 60.);
    assert_eq!(shell.read_with(cx, |s, _| s.nav.panel()), Panel::Rail);

    let full = if cfg!(target_os = "macos") { "cmd-ctrl-b" } else { "secondary-m" };
    cx.simulate_keystrokes("secondary-shift-t");
    cx.simulate_keystrokes(full);
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Recent, Panel::Full));
    cx.simulate_keystrokes("down escape");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.panel()), Panel::Split);
    assert_eq!(text(cx), "# Sous");
    cx.simulate_keystrokes("secondary-shift-t secondary-shift-t");
    assert_eq!(config::load(config::File::Layout), "recent rail 410 0\n");

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("cou");
    cx.simulate_keystrokes("enter secondary-g");
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Graph, Panel::Split));
    assert_eq!(shell.read_with(cx, |s, cx| s.graph.read(cx).size()), (5, 2));
    let spot =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.graph.read(cx).spot(&root.join("Courses.md")));
    let from = spot(cx);
    let to = from + point(px(40.), px(30.));
    cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
    assert!((spot(cx).x - to.x).abs() < px(1.) && (spot(cx).y - to.y).abs() < px(1.));
    let mut linked = Vec::new();
    for _ in 0..2 {
        cx.simulate_keystrokes("tab");
        linked.push(shell.read_with(cx, |s, _| vault::stem(s.pane().path.as_ref().unwrap())));
        assert!(shell.read_with(cx, |s, _| s.recent[0] == root.join("Courses.md")));
    }
    linked.sort();
    assert_eq!(linked, ["Plan", "Test"]);
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| !s.pane().preview && s.recent[0] == *s.pane().path.as_ref().unwrap()));
    assert!(cx.update(|window, cx| shell.read(cx).pane().editor.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("secondary-g");
    cx.simulate_keystrokes(full);
    cx.simulate_keystrokes("tab");
    let open = shell.read_with(cx, |s, _| s.pane().path.clone());
    assert!(shell.read_with(cx, |s, _| s.nav.panel() == Panel::Full && *s.nav.sel() != s.pane().path));
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.nav.panel() == Panel::Split && s.pane().path != open));
}
