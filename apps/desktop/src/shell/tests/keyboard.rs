use super::*;

#[gpui::test]
fn context_menus_walk_with_the_keys(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "menus");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    fs::write(root.join("Beta.md"), "# Beta\n\nword").unwrap();
    fs::create_dir(root.join("Projects")).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Beta.md"), cx);
    });
    cx.run_until_parked();
    let menu = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.menu.as_ref().map(|m| (m.chosen(), s.menu_groups(cx).concat().get(m.chosen().unwrap_or(0)).map(|e| e.0)))
        })
    };
    let focus_in_menu =
        |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| shell.read(cx).menu_focus.is_focused(window));

    cx.simulate_keystrokes("secondary-e");
    shell.update(cx, |s, cx| {
        s.nav.set_sel(Some(root.join("Alpha.md")));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("shift-f10");
    assert_eq!(menu(cx), Some((Some(0), Some("Open"))));
    assert!(focus_in_menu(cx));
    let (at, row) = shell.read_with(cx, |s, _| (s.menu.as_ref().unwrap().at(), s.nav.sel_at().get().unwrap()));
    assert!(at.y >= row.bottom() && at.y < row.bottom() + px(2.) && at.x > row.left(), "under the row: {at:?} {row:?}");
    cx.simulate_keystrokes("up");
    assert_eq!(menu(cx), Some((Some(15), Some("Move to the trash"))));
    cx.simulate_keystrokes("home down");
    assert_eq!(menu(cx), Some((Some(1), Some("Open to the side"))));
    cx.simulate_keystrokes("escape");
    assert!(menu(cx).is_none());
    assert!(cx.update(|window, cx| shell.read(cx).nav.focus().is_focused(window)));
    cx.simulate_keystrokes("menu up up up");
    assert_eq!(menu(cx), Some((Some(13), Some("Move to…"))));
    cx.simulate_keystrokes("enter");
    cx.simulate_input("proj");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(root.join("Projects/Alpha.md").is_file() && !root.join("Alpha.md").exists());
    assert!(cx.update(|window, cx| shell.read(cx).nav.focus().is_focused(window)), "the keys are back in the tree");
    shell.update(cx, |s, cx| {
        s.nav.set_sel(Some(root.join("Projects")));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("menu");
    let entries = shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
    let at = entries.iter().position(|e| *e == "Move to…").unwrap();
    cx.simulate_keystrokes("down ".repeat(at).trim_end());
    cx.simulate_keystrokes("enter");
    cx.simulate_input("proj");
    assert_eq!(
        shell.read_with(cx, |s, cx| s.palette.as_ref().map(|p| p.read(cx).listed())),
        Some(0),
        "Projects is not a choice for itself"
    );
    cx.simulate_keystrokes("escape");
    fs::rename(root.join("Projects/Alpha.md"), root.join("Alpha.md")).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.nav.set_sel(Some(root.join("Alpha.md")));
        cx.notify();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("menu down enter");
    cx.run_until_parked();
    assert!(menu(cx).is_none());
    assert_eq!(
        shell.read_with(cx, |s, _| s.panes.iter().map(|p| p.path.clone()).collect::<Vec<_>>()),
        [Some(root.join("Beta.md")), Some(root.join("Alpha.md"))]
    );

    cx.simulate_keystrokes("secondary-1 secondary-end shift-home");
    cx.simulate_keystrokes("shift-f10");
    assert_eq!(menu(cx), Some((Some(0), Some("Cut"))));
    cx.simulate_keystrokes("down down down");
    assert_eq!(menu(cx), Some((Some(3), Some("Bold"))));
    cx.simulate_keystrokes("enter");
    assert!(menu(cx).is_none());
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()), "# Beta\n\n**word**");
    cx.simulate_keystrokes("menu escape");
    cx.simulate_input("!");
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()), "# Beta\n\n**!**");

    cx.simulate_keystrokes("secondary-shift-p");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    cx.simulate_input("copy the relative path");
    cx.simulate_keystrokes("enter");
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("Beta.md"));
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("copy the link of the note");
    cx.simulate_keystrokes("enter");
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("[[Beta]]"));
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("icon of the note");
    cx.simulate_keystrokes("enter");
    assert_eq!(
        shell.read_with(cx, |s, _| s.icon_pick.as_ref().map(|p| (p.path.clone(), p.chosen))),
        Some((root.join("Beta.md"), 0))
    );
    let icon =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.icons.get(&root.join("Beta.md")).cloned());
    let last = crate::ui::assets::ICON_SET.len();
    cx.simulate_keystrokes("end down");
    assert_eq!(shell.read_with(cx, |s, _| s.icon_pick.as_ref().unwrap().chosen), last);
    cx.simulate_keystrokes("right down left enter");
    let name = |i: usize| crate::ui::assets::ICON_SET[i - 1].0[2..].trim_end_matches(".svg").to_string();
    assert_eq!(icon(cx), Some(name(7)));
    assert!(shell.read_with(cx, |s, _| s.icon_pick.is_none()));
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("icon of the note");
    cx.simulate_keystrokes("enter");
    assert_eq!(shell.read_with(cx, |s, _| s.icon_pick.as_ref().unwrap().chosen), 7);
    cx.simulate_keystrokes("home space");
    assert_eq!(icon(cx), None);
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("icon of the note");
    cx.simulate_keystrokes("enter escape");
    assert!(shell.read_with(cx, |s, _| s.icon_pick.is_none()));
    assert!(cx.update(|window, cx| shell.read(cx).pane().editor.focus_handle(cx).is_focused(window)));
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("show the note's folder");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().listing().is_some()));
}

#[gpui::test]
fn the_board_from_the_keys(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "board-keys");
    let mut text = "---\nkanban: true\n---\n# Project\n\n## C0\n- [ ] A\n- [ ] B\n".to_string();
    for c in 1..12 {
        text.push_str(&format!("\n## C{c}\n"));
    }
    text.push_str("- [ ] Z\n");
    fs::write(root.join("Project.md"), &text).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Project.md"), cx);
    });
    cx.run_until_parked();
    let note =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let at = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().board.at());
    let cards = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            kanban::columns(s.pane().editor.read(cx).text())
                .iter()
                .map(|c| {
                    c.cards.iter().map(|k| format!("{}{}", k.text, if k.done { "✓" } else { "" })).collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
    };
    assert!(cx.update(|window, cx| shell.read(cx).pane().board.focus().is_focused(window)));

    cx.simulate_keystrokes("down");
    assert_eq!(at(cx), Some((0, 1)));
    cx.simulate_keystrokes("alt-down");
    assert_eq!((cards(cx)[0].clone(), at(cx)), (vec!["B".to_string(), "A".to_string()], Some((0, 2))));
    cx.simulate_keystrokes("alt-right");
    assert_eq!((cards(cx)[1].clone(), at(cx)), (vec!["A".to_string()], Some((1, 1))));
    cx.simulate_keystrokes("space");
    assert_eq!(cards(cx)[1], ["A✓"]);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("!");
    cx.simulate_keystrokes("enter");
    assert_eq!(cards(cx)[1], ["A!✓"]);
    cx.simulate_keystrokes("enter");
    cx.simulate_input(" b");
    cx.simulate_keystrokes("enter");
    assert_eq!(cards(cx)[1], ["A! b✓"]);
    cx.simulate_keystrokes("delete");
    assert_eq!((cards(cx)[1].clone(), at(cx)), (Vec::<String>::new(), Some((1, 1))));
    cx.simulate_keystrokes("enter");
    cx.simulate_input("N");
    cx.simulate_keystrokes("enter escape");
    assert_eq!(cards(cx)[1], ["N"]);
    let before = note(cx);
    cx.simulate_keystrokes("up up delete");
    assert_eq!(cards(cx).len(), 11);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(note(cx), before);

    cx.simulate_resize(gpui::size(px(860.), px(720.)));
    cx.run_until_parked();
    let width = cx.update(|window, _| window.viewport_size().width);
    assert!(cx.debug_bounds("column-title-11").is_none_or(|b| b.right() > width), "the last column starts out of view");
    cx.simulate_keystrokes("right right right right right right right right right right");
    cx.run_until_parked();
    assert_eq!(at(cx).map(|a| a.0), Some(11));
    let last = cx.debug_bounds("column-title-11").expect("drawn");
    assert!(last.left() >= px(0.) && last.right() <= width, "{last:?} in a window {width:?} wide");
    cx.simulate_keystrokes("right right enter");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().board.field().as_ref().map(|f| f.0)), Some(kanban::Slot::NewColumn));
    cx.simulate_keystrokes("escape");

    cx.simulate_keystrokes("left left left left left left left left left left left left");
    cx.run_until_parked();
    let offset = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().board.scroll().offset().x);
    let start = offset(cx);
    let card = cx.debug_bounds("card-0-0").unwrap();
    let (left, none) = (gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_down(card.center(), left, none);
    cx.simulate_mouse_move(card.center() + point(px(8.), px(0.)), left, none);
    for x in [18., 14., 11.] {
        cx.simulate_mouse_move(point(width - px(x), card.center().y), left, none);
    }
    assert!(offset(cx) < start, "{:?} then {:?}", start, offset(cx));
    cx.simulate_mouse_up(point(width - px(11.), card.center().y), left, none);
}

#[gpui::test]
fn buttons_from_the_keys(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "buttons");
    fs::write(root.join("Note.md"), "# Note\n").unwrap();
    fs::create_dir(root.join("Projects")).unwrap();
    fs::write(root.join("Projects/Other.md"), "# Other\n").unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Note.md"), cx);
    });
    cx.run_until_parked();
    let press = |cx: &mut gpui::VisualTestContext, key: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_keystrokes(key);
        let os = cx.update(|_, cx| cx.platform_info().os);
        cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse_with_os(key, os).unwrap() });
        cx.run_until_parked();
    };
    let on_button = |cx: &mut gpui::VisualTestContext| {
        cx.update(|w, cx| {
            let s = shell.read(cx);
            w.focused(cx).is_some() && !s.nav.focus().is_focused(w) && !s.pane().editor.focus_handle(cx).is_focused(w)
        })
    };
    let open = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.nav.open().len());
    cx.simulate_keystrokes("secondary-e tab");
    assert!(on_button(cx), "a button has the keys");
    cx.simulate_keystrokes("tab tab");
    let unfolded = open(cx);
    press(cx, "enter");
    let folded = open(cx);
    assert_ne!(folded, unfolded);
    assert!(on_button(cx));
    press(cx, "space");
    assert_ne!(open(cx), folded);
    cx.simulate_keystrokes("shift-tab");
    press(cx, "enter");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    cx.simulate_keystrokes("escape");
    cx.update(|w, cx| w.focus(&shell.read(cx).pane().editor.focus_handle(cx), cx));
    let (fold, before) = (cx.debug_bounds("nav-fold").expect("drawn"), open(cx));
    cx.simulate_click(fold.center(), gpui::Modifiers::none());
    assert_ne!(open(cx), before, "the click pressed it");
    assert!(
        cx.update(|w, cx| shell.read(cx).pane().editor.focus_handle(cx).is_focused(w)),
        "the click left the keys in the note"
    );
}
