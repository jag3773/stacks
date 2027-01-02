use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext, here: &Path) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let word = if cfg!(target_os = "macos") { "alt" } else { "ctrl" };
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("kanban zzz");
    cx.simulate_keystrokes(&format!("{word}-backspace"));
    cx.simulate_input("board");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let on_board = |cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| shell.read(cx).pane().board.focus().is_focused(window))
    };
    assert!(shell.read_with(cx, |s, cx| s.board_shown(cx)) && on_board(cx));
    assert_eq!(text(cx), "---\nkanban: true\n---\n# Board\n\n## To do\n\n## Doing\n\n## Done\n");
    shell.update_in(cx, |s, window, cx| s.board_write(kanban::Slot::New(0), window, cx));
    cx.simulate_input("Café");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("Review");
    cx.simulate_keystrokes("backspace enter escape");
    cx.run_until_parked();
    assert!(
        text(cx).contains("## To do\n- [ ] Café\n- [ ] Revie\n\n## Doing")
            && shell.read_with(cx, |s, cx| s.pane().board.field().is_none() && s.board_shown(cx))
            && on_board(cx)
    );
    shell.update_in(cx, |s, window, cx| s.board_write(kanban::Slot::Card(0, 1), window, cx));
    cx.simulate_input("w");
    cx.simulate_keystrokes("enter");
    shell.update_in(cx, |s, window, cx| s.board_write(kanban::Slot::Column(1), window, cx));
    cx.simulate_input(" it now");
    shell.update_in(cx, |s, window, cx| s.board_write(kanban::Slot::NewColumn, window, cx));
    cx.simulate_input("Later");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).contains("- [ ] Review\n\n## Doing it now\n") && text(cx).ends_with("## Done\n\n## Later\n"));
    shell.update_in(cx, |s, window, cx| s.board_write(kanban::Slot::New(3), window, cx));
    cx.simulate_input("One two three");
    cx.simulate_keystrokes(&format!("{word}-backspace home {word}-shift-right"));
    cx.simulate_input("Zoë");
    cx.simulate_keystrokes("secondary-a secondary-c end");
    cx.simulate_input("+");
    cx.simulate_keystrokes("secondary-v left delete enter escape");
    assert!(text(cx).ends_with("## Later\n- [ ] Zoë two +Zoë two\n"), "{}", text(cx));
    shell.update(cx, |s, cx| s.board_edit(|text| kanban::retitle(text, (3, 0), ""), cx));
    cx.run_until_parked();
    let held = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().board.drag());
    let (none, left) = (gpui::Modifiers::none(), gpui::MouseButton::Left);
    let (first, second) = (cx.debug_bounds("card-0-0").unwrap(), cx.debug_bounds("card-0-1").unwrap());
    let under = cx.debug_bounds("column-rest-2").unwrap().center();
    let (tall, short) = (cx.debug_bounds("column-0").unwrap(), cx.debug_bounds("column-2").unwrap());
    assert_eq!((tall.top(), tall.bottom()), (short.top(), short.bottom()));
    assert!(short.contains(&under) && short.size.height > px(300.), "{short:?}");
    cx.simulate_mouse_down(first.center(), left, none);
    cx.simulate_mouse_move(first.center() + point(px(6.), px(6.)), left, none);
    cx.simulate_mouse_move(second.center() + point(px(0.), px(4.)), left, none);
    assert_eq!(held(cx), Some(((0, 0), (0, 2))));
    cx.simulate_mouse_move(first.center() - point(px(0.), px(4.)), left, none);
    assert_eq!(held(cx), Some(((0, 0), (0, 1))));
    cx.simulate_mouse_move(under, left, none);
    assert_eq!(held(cx), Some(((0, 0), (2, 0))));
    cx.simulate_mouse_up(under, left, none);
    cx.run_until_parked();
    assert_eq!(held(cx), None);
    cx.simulate_keystrokes("secondary-z");
    assert!(text(cx).contains("## To do\n- [ ] Café\n- [ ] Review\n") && on_board(cx));
    cx.simulate_keystrokes("secondary-shift-z");
    assert!(text(cx).contains("## Done\n- [ ] Café\n"));
    shell.update(cx, |s, cx| s.board_edit(|text| kanban::tick(text, (2, 0)), cx));
    assert!(text(cx).contains("## To do\n- [ ] Review\n") && text(cx).contains("## Done\n- [x] Café\n"));
    let corner = cx.update(|window, _| window.viewport_size());
    cx.simulate_click(point(corner.width - px(65.), corner.height - px(31.)), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| !s.board_shown(cx)) && !on_board(cx));
    cx.simulate_keystrokes("secondary-z secondary-z");
    assert!(text(cx).contains("## To do\n- [ ] Café\n- [ ] Review\n"));
    cx.simulate_click(point(corner.width - px(65.), corner.height - px(31.)), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| s.board_shown(cx)));
    let board_file = shell.read_with(cx, |s, _| s.pane().path.clone());
    shell.update(cx, |s, cx| s.open_note(here, cx));
    j.settle(cx);
    cx.simulate_keystrokes("secondary-n");
    cx.run_until_parked();
    cx.simulate_input("---\nkanban: true\n---\n# Week\n\n## Monday\n");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| !s.board_shown(cx) && kanban::is_board(s.pane().editor.read(cx).text())));
    cx.simulate_click(point(corner.width - px(65.), corner.height - px(31.)), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, cx| s.board_shown(cx)));
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(here, cx));
    j.settle(cx);
    for file in board_file.into_iter().chain([root.join("Board.md"), root.join("Week.md")]) {
        fs::remove_file(file).ok();
    }
    j.settle(cx);
}
