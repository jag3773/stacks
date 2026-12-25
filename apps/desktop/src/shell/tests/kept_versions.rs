//! A table or a diagram that another program saves while it is edited here: both versions stay.

use super::*;

/// The other files of the vault called like `name`: the versions kept beside it.
fn copies(root: &Path, name: &str) -> Vec<String> {
    let (stem, extension) = name.rsplit_once('.').unwrap();
    let names = fs::read_dir(root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    let copy = |n: &String| n != name && n.starts_with(&format!("{stem} (")) && n.ends_with(extension);
    names.filter(copy).map(|n| fs::read_to_string(root.join(n)).unwrap()).collect()
}

#[gpui::test]
fn a_table_written_elsewhere_while_edited_keeps_both(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "kept-table");
    let path = root.join("data.csv");
    fs::write(&path, "a,b\n1,2\n").unwrap();
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let sheet = shell.read_with(cx, |s, _| s.shown_sheet().unwrap());
    let edit = |cx: &mut gpui::VisualTestContext, text: &str| {
        shell.update_in(cx, |_, window, cx| window.focus(&sheet.focus_handle(cx), cx));
        cx.simulate_input(text);
        cx.simulate_keystrokes("enter");
        assert!(sheet.read_with(cx, |s, _| s.is_dirty()));
    };
    edit(cx, "9");
    // Same length, so that only the content tells.
    fs::write(&path, "a,b\n1,7\n").unwrap();
    assert!(shell.update(cx, |s, cx| s.flush_sheet(cx)));
    cx.run_until_parked();
    let ours = fs::read_to_string(&path).unwrap();
    assert!(ours.contains('9') && !ours.contains('7'), "{ours}");
    assert_eq!(copies(&root, "data.csv"), ["a,b\n1,7\n"]);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "data (")));
    // The save in the background does the same, and a save over our own text keeps nothing more.
    edit(cx, "8");
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(copies(&root, "data.csv").len(), 1);
    edit(cx, "5");
    fs::write(&path, "theirs\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(copies(&root, "data.csv").contains(&"theirs\n".to_string()), "{:?}", copies(&root, "data.csv"));
    // Deleted elsewhere: what is edited makes it again.
    edit(cx, "4");
    fs::remove_file(&path).unwrap();
    assert!(shell.update(cx, |s, cx| s.flush_sheet(cx)));
    assert!(fs::read_to_string(&path).unwrap().contains('4'));
    assert_eq!(copies(&root, "data.csv").len(), 2);
}

#[gpui::test]
fn a_diagram_written_elsewhere_while_drawn_keeps_both(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "kept-diagram");
    let path = root.join("Plan.svg");
    fs::write(&path, Diagram::blank().to_svg(diagram::COLORS[0])).unwrap();
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let canvas = shell.read_with(cx, |s, _| s.pane().drawing().cloned().unwrap());
    let draw = |cx: &mut gpui::VisualTestContext, at: f32| {
        cx.simulate_input("r");
        let (from, to) = canvas.read_with(cx, |c, _| (c.spot(at, at), c.spot(at + 120., at + 60.)));
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
        cx.run_until_parked();
    };
    let theirs = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    fs::write(&path, theirs).unwrap();
    draw(cx, 0.);
    let shapes = || Diagram::from_svg(&fs::read_to_string(&path).unwrap()).unwrap().shapes.len();
    assert_eq!((shapes(), copies(&root, "Plan.svg")), (1, vec![theirs.to_string()]));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Plan (")));
    draw(cx, 200.);
    assert_eq!((shapes(), copies(&root, "Plan.svg").len()), (2, 1));
}
