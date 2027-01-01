use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    j.load(cx, "Café, café.\n\n| a | cafés |\n| - | ----- |\n| b | CAFÉ  |\n", 0);
    let finding = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.pane().editor.read(cx).finding(cx).map(|(query, at, n)| (query.to_string(), at, n))
        })
    };
    let span = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).span());
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("caféx");
    assert_eq!(finding(cx), Some(("caféx".into(), 0, 0)));
    cx.simulate_keystrokes("backspace");
    assert_eq!((finding(cx), span(cx)), (Some(("café".into(), 1, 4)), 0.."Café".len()));
    cx.simulate_keystrokes("enter enter enter enter");
    assert_eq!(finding(cx), Some(("café".into(), 1, 4)));
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(finding(cx), Some(("café".into(), 4, 4)));
    cx.simulate_keystrokes("alt-c");
    assert_eq!(finding(cx), Some(("café".into(), 1, 2)));
    cx.simulate_keystrokes("alt-w");
    assert_eq!((finding(cx), span(cx)), (Some(("café".into(), 1, 1)), "Café, ".len().."Café, café".len()));
    cx.simulate_keystrokes("alt-c alt-w");
    assert_eq!(finding(cx), Some(("café".into(), 2, 4)));
    cx.simulate_keystrokes("secondary-r");
    cx.simulate_input("winter");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).starts_with("Café, winter.\n"));
    assert_eq!(finding(cx), Some(("café".into(), 2, 3)));
    cx.simulate_keystrokes("secondary-enter");
    assert!(
        text(cx).starts_with("winter, winter.\n")
            && text(cx).contains("winters")
            && !text(cx).to_lowercase().contains("café")
    );
    assert_eq!(finding(cx), Some(("café".into(), 0, 0)));
    cx.simulate_keystrokes("escape");
    assert_eq!(finding(cx), None);
    cx.simulate_keystrokes("secondary-z");
    assert!(text(cx).starts_with("Café, winter.\n") && text(cx).contains("CAFÉ"));
    cx.simulate_keystrokes("secondary-f");
    assert!(finding(cx).is_some_and(|(query, ..)| query.to_lowercase().starts_with("café")));
    cx.simulate_input("winter");
    assert_eq!(finding(cx), Some(("winter".into(), 1, 1)));
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.load("winter winter".into(), 0, cx)));
    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().editor.focus_handle(cx), cx));
    cx.run_until_parked();
    assert_eq!(finding(cx), Some(("winter".into(), 1, 2)));
    cx.simulate_input("x");
    assert_eq!((text(cx), finding(cx)), ("xwinter winter".into(), Some(("winter".into(), 1, 2))));
    cx.simulate_keystrokes("f3");
    assert_eq!(finding(cx), Some(("winter".into(), 2, 2)));
    cx.simulate_keystrokes("alt-w");
    assert_eq!(finding(cx), Some(("winter".into(), 1, 1)));
    cx.simulate_keystrokes("alt-w alt-c alt-c escape");
    assert_eq!(finding(cx), None);
    cx.simulate_keystrokes("f3");
    assert!(finding(cx).is_some());
    cx.simulate_keystrokes("escape");
    assert_eq!(finding(cx), None);
    j.load(cx, "the cat, the dog", 0);
    cx.simulate_keystrokes("secondary-r");
    cx.simulate_input(r"the (\w+)");
    assert_eq!(finding(cx), Some((r"the (\w+)".into(), 0, 0)));
    cx.simulate_keystrokes("alt-r");
    assert_eq!(finding(cx), Some((r"the (\w+)".into(), 1, 2)));
    cx.simulate_keystrokes("tab");
    cx.simulate_input("$1 !");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "cat !, the dog");
    cx.simulate_keystrokes("secondary-enter");
    assert_eq!(text(cx), "cat !, dog !");
    cx.simulate_keystrokes("alt-r escape");
    assert_eq!(finding(cx), None);

    let boxed = "above [ ] done [x] end\n\n| Tasks | Done |\n| ----- | ---- |\n| a     | [ ]  |\n| b     |      |\n";
    j.load(cx, boxed, boxed.len());
    let tick = |cx: &mut gpui::VisualTestContext, needle: &str| {
        let at = boxed.find(needle).unwrap() + 1;
        let spot =
            shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(at).unwrap()) + gpui::point(px(3.), px(0.));
        cx.simulate_click(spot, gpui::Modifiers::none());
    };
    tick(cx, "[ ] done");
    assert!(text(cx).starts_with("above [x] done [x] end"), "{}", text(cx));
    tick(cx, "[x] end");
    assert!(text(cx).starts_with("above [x] done [ ] end"), "{}", text(cx));
    tick(cx, "[ ]  |");
    assert!(text(cx).ends_with("| a     | [x]  |\n| b     |      |\n"), "{}", text(cx));
    cx.simulate_keystrokes("secondary-z");
    assert!(text(cx).ends_with("| a     | [ ]  |\n| b     |      |\n"), "{}", text(cx));
    let hand = |cx: &mut gpui::VisualTestContext, needle: &str, held: gpui::Modifiers| {
        let at = boxed.find(needle).unwrap() + 1;
        let spot =
            shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(at).unwrap()) + gpui::point(px(3.), px(0.));
        cx.simulate_mouse_move(spot, None, held);
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).hand())
    };
    assert_eq!(hand(cx, "[x] end", gpui::Modifiers::none()), Some(CursorStyle::PointingHand));
    assert_eq!(hand(cx, "above", gpui::Modifiers::none()), None);
    let linked = "see [[Groceries]] here\n";
    j.load(cx, linked, 0);
    let over = |cx: &mut gpui::VisualTestContext, held: gpui::Modifiers| {
        let spot = shell
            .read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(linked.find("Groceries").unwrap()).unwrap())
            + gpui::point(px(3.), px(0.));
        cx.simulate_mouse_move(spot, None, held);
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).hand())
    };
    assert_eq!(over(cx, gpui::Modifiers::none()), None);
    assert_eq!(over(cx, secondary_key()), Some(CursorStyle::PointingHand));
    j.load(cx, "`[ ]` or\n\n```\n[ ]\n```\n", 0);
    let code = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(2).unwrap()) + gpui::point(px(3.), px(0.));
    cx.simulate_click(code, gpui::Modifiers::none());
    assert!(text(cx).starts_with("`[ ]` or"));
    j.load(cx, boxed, boxed.find("| b").unwrap() + "| b     | ".len());
    cx.simulate_keystrokes("secondary-enter");
    assert!(text(cx).ends_with("| b     | [ ]  |\n"), "{}", text(cx));
    cx.simulate_keystrokes("secondary-enter");
    assert!(text(cx).ends_with("| b     | [x]  |\n"), "{}", text(cx));

    let words = "alpha beta gamma delta\nsecond\nthird\n";
    j.load(cx, words, 0);
    let spot = |cx: &mut gpui::VisualTestContext, i: usize| {
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).point_of(i).unwrap()) + gpui::point(px(3.), px(0.))
    };
    let selected =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected().to_string());
    let (beta, gamma) = (spot(cx, 7), spot(cx, 13));
    let click = |count| gpui::MouseDownEvent {
        position: beta,
        modifiers: gpui::Modifiers::none(),
        button: gpui::MouseButton::Left,
        click_count: count,
        first_mouse: false,
    };
    cx.simulate_event(click(2));
    assert_eq!(selected(cx), "beta");
    cx.simulate_mouse_move(gamma, gpui::MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(selected(cx), "beta gamma");
    let alpha = spot(cx, 1);
    cx.simulate_mouse_move(alpha, gpui::MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(selected(cx), "alpha beta");
    cx.simulate_mouse_up(alpha, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(gamma, None, gpui::Modifiers::none());
    assert_eq!(selected(cx), "alpha beta");
    cx.simulate_event(click(3));
    let third = spot(cx, words.find("thir").unwrap() + 2);
    cx.simulate_mouse_move(third, gpui::MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(selected(cx), "alpha beta gamma delta\nsecond\nthird");
    cx.simulate_mouse_up(third, gpui::MouseButton::Left, gpui::Modifiers::none());

    let outside = root.join(".config/doodle.excalidraw");
    fs::write(&outside, r#"{"elements":[{"id":"a","type":"ellipse","x":0,"y":0,"width":80,"height":60}]}"#).unwrap();
    shell.update_in(cx, |s, window, cx| s.import_file(&outside, window, cx));
    cx.run_until_parked();
    let (file, canvas) =
        shell.read_with(cx, |s, _| (s.pane().file_path().cloned().unwrap(), s.pane().drawing().cloned().unwrap()));
    assert_eq!(
        (file.file_name().unwrap().to_str(), canvas.read_with(cx, |c, _| c.diagram().shapes.len())),
        (Some("doodle.svg"), 1)
    );
    shell.update(cx, |s, cx| s.export_png(file.clone(), &canvas, cx));
    cx.run_until_parked();
    assert!(fs::read(file.with_extension("png")).unwrap().starts_with(b"\x89PNG"));
    assert!(shell.read_with(cx, |s, _| s.images.contains(&file.with_extension("png")) && !s.told(Tone::Failed, "")));

    shell.update_in(cx, |s, _, cx| {
        s.show_panel(Mode::Tree, Panel::Split, cx);
        s.nav.set_sel(Some(root.join("Project")));
        s.flush(cx);
    });
    shell.update_in(cx, |s, window, cx| s.new_note_in(None, window, cx));
    cx.simulate_input("# Topmost");
    shell.update(cx, |s, cx| s.flush(cx));
    assert!(root.join("Topmost.md").is_file() && !root.join("Project/Topmost.md").exists());

    shell.update(cx, |s, _| s.nav.set_sel(None));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("new folder");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Archive");
    cx.simulate_keystrokes("enter");
    assert!(root.join("Archive").is_dir(), "folder created from the palette");
}
