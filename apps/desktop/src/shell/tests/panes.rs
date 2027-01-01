use super::*;

fn state(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> (String, usize) {
    shell.read_with(cx, |s, _| (s.layout.write(), s.group()))
}

fn areas(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Vec<Bounds<Pixels>> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let count = shell.read_with(cx, |s, _| s.groups.len());
    (0..count).map(|g| cx.debug_bounds(leak(format!("pane-{g}"))).unwrap_or_else(|| panic!("pane-{g}"))).collect()
}

fn lone(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, group: usize) -> Bounds<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let count = shell.read_with(cx, |s, _| s.groups.len());
    for other in (0..count).filter(|g| *g != group) {
        assert!(cx.debug_bounds(leak(format!("pane-{other}"))).is_none(), "pane {other} is drawn too");
    }
    cx.debug_bounds(leak(format!("pane-{group}"))).unwrap()
}

fn apart(areas: &[Bounds<Pixels>]) {
    for (i, a) in areas.iter().enumerate() {
        assert!(
            a.size.width >= pane::MIN_PANE - px(40.) && a.size.height >= pane::MIN_PANE_H - px(40.),
            "pane {i} too small: {a:?}"
        );
        for b in &areas[i + 1..] {
            let overlap = a.left() < b.right() - px(1.)
                && b.left() < a.right() - px(1.)
                && a.top() < b.bottom() - px(1.)
                && b.top() < a.bottom() - px(1.);
            assert!(!overlap, "{a:?} overlaps {b:?}");
        }
    }
}

#[gpui::test]
fn panes_split_move_resize_and_come_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "panes");
    let note = |name: &str| root.join(format!("{name}.md"));
    for name in ["Alpha", "Beta", "Gamma", "Delta"] {
        fs::write(note(name), format!("# {name}\n\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1400.), px(900.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Alpha"), window, cx));
    cx.run_until_parked();
    let choose = |cx: &mut gpui::VisualTestContext, name: &str| {
        cx.simulate_input(name);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };

    cx.simulate_keystrokes("secondary-\\");
    choose(cx, "beta");
    assert_eq!(state(&shell, cx), ("row(0.5 0, 0.5 1)".into(), 1));
    cx.simulate_keystrokes("secondary-alt-\\");
    choose(cx, "gamma");
    assert_eq!(state(&shell, cx), ("row(0.5 0, 0.5 col(0.5 1, 0.5 2))".into(), 2));
    let three = areas(&shell, cx);
    apart(&three);
    assert!(
        three[1].bottom() <= three[2].top() + px(0.5) && (three[1].left() - three[2].left()).abs() < px(0.5),
        "{three:?}"
    );
    assert!(three[0].right() <= three[1].left() + px(0.5), "{three:?}");

    let mac = cfg!(target_os = "macos");
    let (up, left) = if mac { ("cmd-alt-up", "cmd-alt-left") } else { ("alt-shift-up", "alt-shift-left") };
    cx.simulate_keystrokes(up);
    assert_eq!(state(&shell, cx).1, 1);
    cx.simulate_keystrokes(left);
    assert_eq!(state(&shell, cx).1, 0);
    cx.simulate_keystrokes(left);
    assert_eq!(state(&shell, cx).1, 0);

    cx.simulate_keystrokes("secondary-p");
    choose(cx, "delta");
    assert_eq!(shell.read_with(cx, |s, _| s.groups[0].tabs.len()), 2);
    cx.dispatch_action(TabToDown);
    cx.run_until_parked();
    assert_eq!(state(&shell, cx), ("row(0.5 col(0.5 0, 0.5 3), 0.5 col(0.5 1, 0.5 2))".into(), 3));
    cx.dispatch_action(TabToDown);
    cx.run_until_parked();
    assert_eq!(state(&shell, cx).0, "row(0.5 col(0.5 0, 0.5 3), 0.5 col(0.5 1, 0.5 2))");
    cx.dispatch_action(TabToRight);
    cx.run_until_parked();
    assert_eq!(state(&shell, cx), ("row(0.5 0, 0.5 col(0.5 1, 0.5 2))".into(), 2));
    assert_eq!(shell.read_with(cx, |s, _| s.groups[2].tabs.len()), 2);

    let border = cx.debug_bounds("pane-border--0").unwrap().center();
    cx.simulate_mouse_down(border, MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_move(point(px(0.), border.y), MouseButton::Left, gpui::Modifiers::none());
    cx.simulate_mouse_up(point(px(0.), border.y), MouseButton::Left, gpui::Modifiers::none());
    let dragged = areas(&shell, cx);
    apart(&dragged);
    assert!((dragged[0].size.width - pane::MIN_PANE).abs() < px(8.), "{dragged:?}");
    let border = cx.debug_bounds("pane-border--0").unwrap().center();
    cx.simulate_event(gpui::MouseDownEvent {
        position: border,
        modifiers: gpui::Modifiers::none(),
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(border, MouseButton::Left, gpui::Modifiers::none());
    assert_eq!(state(&shell, cx).0, "row(0.5 0, 0.5 col(0.5 1, 0.5 2))");

    cx.simulate_keystrokes("alt-shift-enter");
    assert_eq!(shell.read_with(cx, |s, _| s.zoomed), Some(2));
    let alone = lone(&shell, cx, 2);
    assert!(alone.size.width > px(1000.) && alone.size.height > px(800.), "{alone:?}");
    cx.simulate_keystrokes("alt-shift-enter");
    assert_eq!(shell.read_with(cx, |s, _| s.zoomed), None);

    fold_panel(&shell, cx);
    cx.simulate_resize(size(px(420.), px(720.)));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.alone()), None);
    cx.simulate_resize(size(px(320.), px(720.)));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.alone()), Some(2));
    let alone = lone(&shell, cx, 2);
    assert!(alone.size.width >= px(270.) && alone.size.height > px(600.), "{alone:?}");
    cx.simulate_resize(size(px(1400.), px(900.)));
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.alone()), None);
    apart(&areas(&shell, cx));

    let (again, cx2) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx2.run_until_parked();
    let back = again.read_with(cx2, |s, _| {
        (s.layout.write(), s.groups.iter().map(|g| s.panes[g.shown].path.clone()).collect::<Vec<_>>())
    });
    assert_eq!(back.0, "row(0.5 0, 0.5 col(0.5 1, 0.5 2))");
    assert_eq!(back.1[0], Some(note("Alpha")));
    assert_eq!(back.1[2], Some(note("Delta")));

    cx.simulate_resize(size(px(900.), px(560.)));
    let before = state(&shell, cx).0;
    cx.simulate_keystrokes("secondary-alt-\\");
    cx.run_until_parked();
    assert_eq!(state(&shell, cx).0, before);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "No room")));
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("secondary-\\");
    cx.run_until_parked();
    assert_eq!(state(&shell, cx).0, before);

    while shell.read_with(cx, |s, _| s.groups.len()) > 1 {
        cx.simulate_keystrokes("secondary-w");
        cx.run_until_parked();
    }
    assert_eq!(state(&shell, cx).0, "0");
}

#[gpui::test]
fn tabs_dragged_into_place(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tab-drag");
    let note = |name: &str| root.join(format!("{name}.md"));
    for name in ["Alpha", "Beta", "Gamma"] {
        fs::write(note(name), format!("# {name}\n\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1400.), px(900.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Alpha"), window, cx));
    for name in ["beta", "gamma"] {
        cx.simulate_keystrokes("secondary-p");
        cx.simulate_input(name);
        cx.simulate_keystrokes("enter");
    }
    cx.run_until_parked();
    let names = |cx: &mut gpui::VisualTestContext, group: usize| {
        shell.read_with(cx, |s, _| {
            s.groups[group].tabs.iter().map(|&t| vault::stem(s.panes[t].path.as_ref().unwrap())).collect::<Vec<_>>()
        })
    };
    assert_eq!(names(cx, 0), ["Alpha", "Beta", "Gamma"]);
    let none = gpui::Modifiers::none();
    let tab = |cx: &mut gpui::VisualTestContext, name: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let id = shell.read_with(cx, |s, _| s.pane_showing(&note(name)).unwrap());
        cx.debug_bounds(leak(format!("tab-{id}"))).unwrap()
    };
    let hold = |cx: &mut gpui::VisualTestContext, name: &str, to: Point<Pixels>| {
        let from = tab(cx, name).center();
        cx.simulate_mouse_down(from, MouseButton::Left, none);
        cx.simulate_mouse_move(from + point(px(12.), px(2.)), MouseButton::Left, none);
        cx.simulate_mouse_move(to, MouseButton::Left, none);
        cx.run_until_parked();
    };
    let aims = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| (s.tab_aim, s.pane_aim));

    let last = tab(cx, "Gamma");
    let to = point(last.right() - px(8.), last.center().y);
    hold(cx, "Alpha", to);
    assert_eq!(aims(cx), (Some((0, 3)), None));
    let line = cx.debug_bounds("tab-aim").unwrap();
    assert!((line.right() - last.right()).abs() <= px(1.5) && line.size.width < px(3.), "{line:?} {last:?}");
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(names(cx, 0), ["Beta", "Gamma", "Alpha"]);
    assert_eq!(aims(cx), (None, None));
    let first = tab(cx, "Beta");
    let to = point(first.left() + px(8.), first.center().y);
    hold(cx, "Alpha", to);
    assert_eq!(aims(cx), (Some((0, 0)), None));
    cx.simulate_mouse_up(to, MouseButton::Left, none);
    assert_eq!(names(cx, 0), ["Alpha", "Beta", "Gamma"]);
    let own = tab(cx, "Beta").center();
    hold(cx, "Beta", own + point(px(14.), px(0.)));
    cx.simulate_mouse_up(own, MouseButton::Left, none);
    assert_eq!(names(cx, 0), ["Alpha", "Beta", "Gamma"]);

    let area = cx.debug_bounds("pane-0").unwrap();
    hold(cx, "Gamma", area.center());
    assert_eq!(aims(cx), (None, None));
    let edge = point(area.right() - px(20.), area.center().y);
    cx.simulate_mouse_move(edge, MouseButton::Left, none);
    assert_eq!(aims(cx), (None, Some((0, Zone::Edge(Side::Right)))));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tint = cx.debug_bounds("pane-tint").unwrap();
    assert!(
        (tint.left() - area.center().x).abs() < px(1.) && (tint.right() - area.right()).abs() < px(1.),
        "{tint:?} {area:?}"
    );
    cx.simulate_mouse_up(edge, MouseButton::Left, none);
    assert_eq!(state(&shell, cx), ("row(0.5 0, 0.5 1)".into(), 1));
    assert_eq!((names(cx, 0), names(cx, 1)), (vec!["Alpha".to_string(), "Beta".into()], vec!["Gamma".to_string()]));

    let other = cx.debug_bounds("pane-1").unwrap().center();
    hold(cx, "Beta", other);
    assert_eq!(aims(cx), (None, Some((1, Zone::Center))));
    cx.simulate_mouse_up(other, MouseButton::Left, none);
    assert_eq!((names(cx, 0), names(cx, 1)), (vec!["Alpha".to_string()], vec!["Gamma".to_string(), "Beta".into()]));

    let below = {
        let a = cx.debug_bounds("pane-0").unwrap();
        point(a.center().x, a.bottom() - px(10.))
    };
    hold(cx, "Beta", below);
    assert_eq!(aims(cx), (None, Some((0, Zone::Edge(Side::Down)))));
    cx.simulate_keystrokes("escape");
    assert_eq!(aims(cx), (None, None));
    cx.simulate_mouse_up(below, MouseButton::Left, none);
    assert_eq!(state(&shell, cx).0, "row(0.5 0, 0.5 1)");
    assert_eq!(names(cx, 1), ["Gamma", "Beta"]);

    cx.simulate_resize(size(px(760.), px(720.)));
    let a = cx.debug_bounds("pane-1").unwrap();
    let edge = point(a.left() + px(10.), a.center().y);
    hold(cx, "Beta", edge);
    assert_eq!(aims(cx), (None, None));
    cx.simulate_mouse_up(edge, MouseButton::Left, none);
    assert_eq!(state(&shell, cx).0, "row(0.5 0, 0.5 1)");
    let rail = point(px(10.), px(300.));
    hold(cx, "Beta", rail);
    assert_eq!(aims(cx), (None, None));
    cx.simulate_mouse_up(rail, MouseButton::Left, none);
    assert_eq!((names(cx, 0), names(cx, 1)), (vec!["Alpha".to_string()], vec!["Gamma".to_string(), "Beta".into()]));
}

#[gpui::test]
fn an_outside_write_keeps_the_place(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside-write");
    let path = root.join("Long.md");
    let lines: String = (0..300).map(|i| format!("Verse {i}\n\n")).collect();
    fs::write(&path, format!("# Long\n\n{lines}")).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(900.), px(700.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let at = fs::read_to_string(&path).unwrap().find("Verse 150").unwrap();
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.set_view(at, 2400., cx)));
    cx.run_until_parked();
    let before = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).view());

    let mut text = fs::read_to_string(&path).unwrap();
    text.push_str("\n## Written by an agent\n");
    fs::write(&path, &text).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let (after, shown) =
        shell.read_with(cx, |s, cx| (s.pane().editor.read(cx).view(), s.pane().editor.read(cx).text().to_string()));
    assert!(shown.contains("Written by an agent"));
    assert_eq!(after, before, "the reader was moved");
    fs::write(&path, "# Long\n\nShort é\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let (at, _) = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).view());
    assert_eq!(at, "# Long\n\nShort é\n".len());
}

#[gpui::test]
fn the_watcher_waits_for_the_first_read(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "first-read");
    let seen =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Outside"));
    let wait = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..2 {
            cx.executor().advance_clock(Duration::from_secs(3));
            cx.run_until_parked();
        }
    };
    assert!(!shell.read_with(cx, |s, _| s.scanning), "the first read of an opened vault ends");
    shell.update(cx, |s, _| s.scanning = true);
    fs::write(root.join("Outside.md"), "# Outside\n").unwrap();
    wait(cx);
    assert!(!seen(cx), "the vault was read beside its first read");
    shell.update(cx, |s, _| s.scanning = false);
    wait(cx);
    assert!(seen(cx));
    let _ = fs::remove_dir_all(&root);
}

#[gpui::test]
fn an_outside_write_redraws_the_open_diagram(cx: &mut TestAppContext) {
    use logic::diagram::{self, Diagram, Form};
    let (root, shell, cx, _config) = start(cx, "outside-diagram");
    let path = root.join("Diagram.svg");
    let mut first = Diagram::default();
    first.add_shape(Form::Rect, 0., 0., 120., 60.);
    fs::write(&path, first.to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(900.), px(700.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let canvas = shell.read_with(cx, |s, _| s.pane().drawing().cloned()).expect("the diagram opens in its canvas");
    let view = canvas.read_with(cx, |c, _| c.spot(0., 0.));

    let mut second = first.clone();
    second.add_shape(Form::Ellipse, 300., 0., 120., 80.);
    fs::write(&path, second.to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shapes.len()), 2, "the canvas shows the diagram as it is now");
    assert_eq!(canvas.read_with(cx, |c, _| c.spot(0., 0.)), view, "the view moved");
    assert!(shell.read_with(cx, |s, _| s.pane().drawing() == Some(&canvas)), "the same canvas, not a new one");

    shell.update_in(cx, |s, window, cx| window.focus(&s.pane().drawing().unwrap().focus_handle(cx), cx));
    cx.simulate_keystrokes("secondary-z");
    cx.run_until_parked();
    assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shapes.len()), 1);
    assert_eq!(Diagram::from_svg(&fs::read_to_string(&path).unwrap()).unwrap().shapes.len(), 1);

    shell.update(cx, |s, cx| s.rescan(cx));
    fs::write(&path, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shapes.len()), 1);
}

#[gpui::test]
fn an_outside_write_while_typing_is_merged(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "outside-typing");
    let path = root.join("Plan.md");
    fs::write(&path, "# Plan\n\nFirst café line\nSecond café line\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
    cx.run_until_parked();
    let text =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let typing_at = |cx: &mut gpui::VisualTestContext, needle: &str, typed: &str| {
        let at = text(cx).find(needle).unwrap() + needle.len();
        shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.set_view(at, 0., cx)));
        cx.simulate_input(typed);
    };
    let save = |cx: &mut gpui::VisualTestContext| {
        cx.executor().advance_clock(SAVED);
        cx.run_until_parked();
    };

    typing_at(cx, "First café line", " typed");
    fs::write(&path, "# Plan\n\nFirst café line\nSecond café line\n\n## Agent 🙂\n").unwrap();
    save(cx);
    let both = "# Plan\n\nFirst café line typed\nSecond café line\n\n## Agent 🙂\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), both);
    assert_eq!(text(cx), both);
    let cursor = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).view().0);
    assert_eq!(cursor, both.find(" typed").unwrap() + " typed".len(), "the cursor stays where the user types");
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.undo(cx)));
    assert_eq!(text(cx), "# Plan\n\nFirst café line typed\nSecond café line\n");
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.redo(cx)));
    save(cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), both);

    typing_at(cx, "Second café line", " here");
    fs::write(&path, both.replace("Second café line", "Second café line agent")).unwrap();
    save(cx);
    assert_eq!(fs::read_to_string(&path).unwrap(), both.replace("Second café line", "Second café line here"));
    let date = logic::lang::date_name(platform::clock::today());
    let copy = root.join(format!("Plan (conflict {date}).md"));
    assert_eq!(fs::read_to_string(&copy).unwrap(), both.replace("Second café line", "Second café line agent"));
    let said = shell.read_with(cx, |s, _| s.toasts.iter().map(|t| (t.tone, t.text.clone())).collect::<Vec<_>>());
    assert!(
        said.iter().any(|(tone, text)| *tone == Tone::Info && text.ends_with(&format!("Plan (conflict {date})"))),
        "{said:?}"
    );
    typing_at(cx, "Second café line here", "!");
    fs::write(&path, both.replace("Second café line", "again")).unwrap();
    save(cx);
    assert_eq!(
        fs::read_to_string(root.join(format!("Plan (conflict {date}) 2.md"))).unwrap(),
        both.replace("Second café line", "again")
    );
    assert_eq!(fs::read_to_string(&copy).unwrap(), both.replace("Second café line", "Second café line agent"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        typing_at(cx, "First café line typed", "?");
        let theirs = text(cx).replace("First café line typed?", "First agent");
        fs::write(&path, &theirs).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o555)).unwrap();
        save(cx);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs, "the agent's text was overwritten");
        let failed = shell.read_with(cx, |s, _| s.toasts.iter().any(|t| t.tone == Tone::Failed));
        assert!(failed);
    }
}

#[gpui::test]
fn an_agent_shows_a_file(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "agent-show");
    fs::write(root.join("Opened.md"), "# Opened\n").unwrap();
    fs::create_dir_all(root.join("Folder é")).unwrap();
    fs::write(root.join("Folder é/Émile 🙂.md"), "# Émile 🙂\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join("Opened.md"), window, cx));
    cx.run_until_parked();
    let shown = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().path.clone());
    let tabs = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.panes.len());
    let before = tabs(cx);

    let asked = root.join("Folder é/Émile 🙂.md");
    assert_eq!(shell.update_in(cx, |s, window, cx| s.show_asked(&asked, window, cx)), Ok(()));
    cx.run_until_parked();
    assert_eq!(shown(cx), Some(asked.clone()));
    assert_eq!(tabs(cx), before + 1, "in a tab of its own: the open note stays");
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join("Opened.md"), window, cx));
    assert_eq!(shell.update_in(cx, |s, window, cx| s.show_asked(&asked, window, cx)), Ok(()));
    assert_eq!((shown(cx), tabs(cx)), (Some(asked), before + 1));
    let other_way = root.join("Folder é/../Opened.md");
    assert_eq!(shell.update_in(cx, |s, window, cx| s.show_asked(&other_way, window, cx)), Ok(()));
    assert_eq!(shown(cx), Some(root.join("Opened.md")));

    let missing = root.join("Missing.md");
    assert!(
        shell.update_in(cx, |s, window, cx| s.show_asked(&missing, window, cx)).unwrap_err().starts_with("no file at")
    );
    let elsewhere = std::env::temp_dir().join(format!("stacks-elsewhere-{}.md", std::process::id()));
    fs::write(&elsewhere, "# Elsewhere\n").unwrap();
    let refused = shell.update_in(cx, |s, window, cx| s.show_asked(&elsewhere, window, cx)).unwrap_err();
    assert!(refused.starts_with("Stacks has another vault open"), "{refused}");
    fs::remove_file(&elsewhere).ok();
    assert_eq!(shown(cx), Some(root.join("Opened.md")), "a refusal changes nothing");

    let diagram = root.join("Diagram.svg");
    let mut d = Diagram::default();
    d.add_shape(diagram::Form::Rect, 0., 0., 120., 60.);
    fs::write(&diagram, d.to_svg(diagram::COLORS[0])).unwrap();
    assert_eq!(shell.update_in(cx, |s, window, cx| s.show_asked(&diagram, window, cx)), Ok(()));
    assert!(shell.read_with(cx, |s, _| s.pane().drawing().is_some()));
}
