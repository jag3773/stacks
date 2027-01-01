use super::*;
use platform::config;

fn tabs(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext, group: usize) -> (Vec<Option<PathBuf>>, usize) {
    shell.read_with(cx, |s, _| {
        let g = &s.groups[group];
        (g.tabs.iter().map(|&t| s.panes[t].path.clone()).collect(), g.tabs.iter().position(|&t| t == g.shown).unwrap())
    })
}

#[gpui::test]
fn tabs_open_switch_close_and_come_back(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs");
    let note = |name: &str| root.join(format!("{name}.md"));
    for name in ["Alpha", "Beta", "Gamma"] {
        fs::write(note(name), format!("# {name}\n\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Alpha"), window, cx));
    cx.simulate_keystrokes("secondary-e");
    cx.run_until_parked();
    let top = cx.debug_bounds("sheet-0").unwrap().top();

    let click = |cx: &mut gpui::VisualTestContext, name: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let at = cx.debug_bounds(leak(name.to_string())).unwrap_or_else(|| panic!("{name}")).center();
        cx.simulate_click(at, gpui::Modifiers::none());
        cx.run_until_parked();
    };
    click(cx, "nav-row-Beta");
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("gamma");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    let all = |names: &[&str]| names.iter().map(|n| Some(note(n))).collect::<Vec<_>>();
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta", "Gamma"]), 2));
    click(cx, "nav-row-Alpha");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta", "Gamma"]), 0));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("gamma");
    cx.simulate_keystrokes("enter");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta", "Gamma"]), 2));
    let (bar, pane) = (cx.debug_bounds("tabs-0").unwrap(), cx.debug_bounds("pane-0").unwrap());
    assert!(
        bar.bottom() <= pane.top() + px(0.5)
            && bar.left() >= pane.left() - px(0.5)
            && bar.right() <= pane.right() + px(0.5),
        "{bar:?} over {pane:?}"
    );
    assert!(
        (bar.top() - top).abs() < px(0.5) && (pane.top() - top - px(43.)).abs() < px(1.),
        "the tabs take 43 px at the top of the sheet: {bar:?} {pane:?}"
    );
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)), vec!["Alpha", "Beta", "Gamma"]);

    cx.simulate_keystrokes("ctrl-tab");
    assert_eq!(tabs(&shell, cx, 0).1, 0);
    cx.simulate_keystrokes("ctrl-shift-tab");
    assert_eq!(tabs(&shell, cx, 0).1, 2);
    cx.simulate_keystrokes("ctrl-shift-pageup ctrl-shift-pageup ctrl-shift-pageup");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Gamma", "Alpha", "Beta"]), 0));

    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Beta"), window, cx));
    cx.run_until_parked();
    assert_eq!(tabs(&shell, cx, 0), (all(&["Gamma", "Alpha", "Beta"]), 2));
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("écrit");
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(fs::read_to_string(note("Beta")).unwrap(), "# Beta\n\nécrit");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Gamma", "Alpha"]), 1));
    cx.simulate_input("!");
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()), "# Alpha\n\n!");
    cx.simulate_keystrokes("secondary-alt-t");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Gamma", "Alpha", "Beta"]), 2));

    let before = fs::read_dir(&root).unwrap().count();
    cx.simulate_keystrokes("secondary-n");
    assert_eq!(tabs(&shell, cx, 0).0.len(), 4);
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)[3].clone()), "Nouvelle note");
    cx.simulate_input("# Brouillon");
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)[3].clone()), "Brouillon");
    cx.simulate_keystrokes("secondary-a backspace secondary-w");
    assert_eq!(tabs(&shell, cx, 0).0.len(), 3);
    assert_eq!(fs::read_dir(&root).unwrap().count(), before);

    let gamma = shell.read_with(cx, |s, _| s.groups[0].tabs[0]);
    let at = cx.debug_bounds(leak(format!("tab-{gamma}"))).unwrap().center();
    cx.simulate_event(gpui::MouseDownEvent {
        button: MouseButton::Middle,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 1,
        first_mouse: false,
    });
    cx.simulate_event(gpui::MouseUpEvent {
        button: MouseButton::Middle,
        position: at,
        modifiers: gpui::Modifiers::none(),
        click_count: 1,
    });
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta"]), 1));
    cx.simulate_keystrokes("secondary-w");
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("tabs-0"), Some(bar));
    for _ in 0..2 {
        cx.simulate_keystrokes("secondary-w");
        settle(cx);
        assert_eq!(tabs(&shell, cx, 0), (vec![None], 0));
        assert!(cx.debug_bounds("tab-close-0").is_none(), "nothing to close");
    }
    cx.simulate_keystrokes("secondary-alt-t");
    settle(cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha"]), 0));
    let at = cx.debug_bounds("tab-close-0").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
    assert_eq!(tabs(&shell, cx, 0), (vec![None], 0));
    cx.simulate_keystrokes("secondary-alt-t");
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha"]), 0));
    assert!(cx.debug_bounds("tabs-more-0").is_none(), "one tab: the bar holds them all");

    fs::create_dir(root.join("Ici")).unwrap();
    fs::create_dir(root.join("Là")).unwrap();
    fs::write(root.join("Ici/Plan.md"), "# Plan\n").unwrap();
    fs::write(root.join("Là/Plan.md"), "# Plan\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("Ici/Plan.md"), window, cx);
        s.open(&root.join("Là/Plan.md"), window, cx);
    });
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)), vec!["Alpha", "Plan · Ici", "Plan · Là"]);

    for n in 0..30 {
        fs::write(root.join(format!("Note {n:02} au nom assez long pour remplir.md")), "x").unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    for n in 0..30 {
        let path = root.join(format!("Note {n:02} au nom assez long pour remplir.md"));
        shell.update_in(cx, |s, window, cx| s.open(&path, window, cx));
    }
    cx.run_until_parked();
    cx.run_until_parked();
    let bar = cx.debug_bounds("tabs-0").unwrap();
    for (keys, which) in [("", 32), ("ctrl-tab", 0), ("ctrl-shift-tab", 32)] {
        if !keys.is_empty() {
            cx.simulate_keystrokes(keys);
        }
        cx.run_until_parked();
        let tab = shell.read_with(cx, |s, _| s.groups[0].tabs[which]);
        let shown = cx.debug_bounds(leak(format!("tab-{tab}"))).unwrap();
        assert!(
            shown.left() >= bar.left() - px(0.5) && shown.right() <= bar.right() + px(0.5),
            "tab {which} {shown:?} out of {bar:?}"
        );
    }
    let more = cx.debug_bounds("tabs-more-0").expect("a button for the tabs the bar has no room for");
    assert!(more.right() <= bar.right() && more.left() >= cx.debug_bounds("tabs-row-0").unwrap().right());
    cx.simulate_click(more.center(), gpui::Modifiers::none());
    cx.simulate_input("alpha");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(tabs(&shell, cx, 0).1, 0);
    cx.simulate_keystrokes("ctrl-shift-tab");

    let saved = config::load(config::File::Panes);
    assert!(
        saved.starts_with("v3 0\n")
            && saved.contains(&format!("{}\t{}", note("Alpha").display(), root.join("Ici/Plan.md").display())),
        "{saved}"
    );
    fs::remove_file(root.join("Ici/Plan.md")).unwrap();
    let recent = vec![note("Gamma")];
    let (again, cx2) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), recent, window, cx));
    cx2.run_until_parked();
    let (open, shown) = tabs(&again, cx2, 0);
    assert_eq!(open.len(), 32);
    assert_eq!((open[0].clone(), open[1].clone(), shown), (Some(note("Alpha")), Some(root.join("Là/Plan.md")), 31));
    let bar = cx2.debug_bounds("tabs-0").unwrap();
    let tab = again.read_with(cx2, |s, _| s.groups[0].tabs[31]);
    let last = cx2.debug_bounds(leak(format!("tab-{tab}"))).unwrap();
    assert!(last.right() <= bar.right() + px(0.5), "{last:?} out of {bar:?}");
}

#[gpui::test]
fn the_tree_previews_in_a_single_tab(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-preview");
    let note = |name: &str| root.join(format!("{name}.md"));
    for name in ["Alpha", "Beta", "Gamma"] {
        fs::write(note(name), format!("# {name}\n\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Alpha"), window, cx));
    let all = |names: &[&str]| names.iter().map(|n| Some(note(n))).collect::<Vec<_>>();
    let preview =
        |shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.pane().preview);
    let browse = |name: &str, cx: &mut gpui::VisualTestContext| {
        shell.update_in(cx, |s, window, cx| s.preview_note(&note(name), window, cx))
    };

    shell.update_in(cx, |s, window, cx| window.focus(s.nav.focus(), cx));
    browse("Beta", cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta"]), 1));
    assert!(preview(&shell, cx));
    browse("Gamma", cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Gamma"]), 1));
    browse("Alpha", cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Gamma"]), 0));
    browse("Beta", cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta"]), 1));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Beta"), window, cx));
    assert!(!preview(&shell, cx));
    browse("Gamma", cx);
    assert_eq!(tabs(&shell, cx, 0), (all(&["Alpha", "Beta", "Gamma"]), 2));

    shell.update_in(cx, |s, window, cx| s.open_from_nav(&note("Gamma"), window, cx));
    cx.simulate_keystrokes("secondary-n secondary-n");
    assert_eq!(tabs(&shell, cx, 0).0.len(), 4);
    shell.update_in(cx, |s, window, cx| s.open_wiki("Delta", window, cx));
    settle(cx);
    assert_eq!(tabs(&shell, cx, 0).0.len(), 4);
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)[3].clone()), "Delta");
    fs::write(root.join("rapport.pdf"), "%PDF").unwrap();
    shell.update_in(cx, |s, window, cx| s.open(&root.join("rapport.pdf"), window, cx));
    assert_eq!(tabs(&shell, cx, 0).0.len(), 4);
    assert_eq!(shell.read_with(cx, |s, _| s.opened.last().cloned()), Some(root.join("rapport.pdf")));
}

#[gpui::test]
fn tabs_stay_in_their_row_and_clear_of_the_window_buttons(cx: &mut TestAppContext) {
    let root = TempDir::new("tab-pills");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let notes: Vec<PathBuf> = (0..12)
        .map(|i| match i {
            3 => root.join(format!("{}.md", "Z".repeat(80))),
            _ => root.join(format!("Une note au titre vraiment très long, numéro {i} ✨ 日本語.md")),
        })
        .collect();
    for note in &notes {
        fs::write(note, "# Titre\n").unwrap();
    }
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell = Shell::new(Some(root.clone()), vec![notes[0].clone()], window, cx);
        shell.client = true;
        shell
    });
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| {
        for note in &notes[1..] {
            s.add_tab(window, cx);
            s.open_note(note, cx);
        }
    });
    fold_panel(&shell, cx);
    let settle = |cx: &mut gpui::VisualTestContext| {
        for _ in 0..4 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
    };
    for (keys, zoom) in
        [("secondary-- ".repeat(5), 11.), ("secondary-0 ".into(), 16.), ("secondary-= ".repeat(16), 32.)]
    {
        cx.simulate_keystrokes(keys.trim_end());
        assert_eq!(shell.read_with(cx, |s, _| s.theme.size), zoom);
        let scale = if zoom < 16. {
            0.85
        } else if zoom > 16. {
            1.5
        } else {
            1.
        };
        for width in [420., 860., 1600.] {
            cx.simulate_resize(size(px(width), px(600.)));
            settle(cx);
            let what = format!("{width} px at zoom {zoom}");
            let (bar, row, buttons) = (
                cx.debug_bounds("tabs-0").unwrap(),
                cx.debug_bounds("tabs-row-0").unwrap(),
                cx.debug_bounds("window-pill").unwrap(),
            );
            assert!(
                row.right() <= buttons.left() + px(0.5),
                "{what}: the row {row:?} runs under the buttons {buttons:?}"
            );
            assert!(row.size.width > px(0.), "{what}: no room for a tab");
            let shown = shell.read_with(cx, |s, _| s.groups[0].shown);
            let mut drawn = 0;
            for tab in 0..12 {
                let Some(pill) = cx
                    .debug_bounds(leak(format!("tab-{tab}")))
                    .filter(|b| b.right() > row.left() && b.left() < row.right())
                else {
                    continue;
                };
                drawn += 1;
                assert!((f32::from(pill.size.height) - 42. * scale).abs() < 1.5, "{what}: tab {tab} is {pill:?} high");
                assert!(f32::from(pill.size.width) <= 200. * scale + 1., "{what}: tab {tab} is {pill:?} wide");
                assert!(
                    pill.top() >= bar.top() && pill.bottom() <= bar.bottom(),
                    "{what}: tab {tab} {pill:?} out of the bar {bar:?}"
                );
            }
            assert!(drawn >= 1, "{what}: no tab in view");
            let pill = cx.debug_bounds(leak(format!("tab-{shown}"))).expect("the tab shown is drawn");
            assert!(pill.size.width >= px(60.), "{what}: the tab shown is squeezed to {pill:?}");
            let line = cx.debug_bounds("tab-line-0").expect("the tab shown stands on a line");
            assert!(
                line.left() == pill.left() && line.right() == pill.right() && line.bottom() == pill.bottom(),
                "{what}: {line:?} under {pill:?}"
            );
            if zoom == 16. {
                assert!(
                    (pill.center().y - buttons.center().y).abs() < px(1.),
                    "{what}: pill {pill:?} and buttons {buttons:?} are not level"
                );
            }
        }
    }
}

#[gpui::test]
fn failed_save_keeps_the_tab_and_its_edits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-save-failure");
    let alpha = root.join("Alpha.md");
    let beta = root.join("Beta.md");
    let original = "# Alpha\n\noriginal";
    fs::write(&alpha, original).unwrap();
    fs::write(&beta, "# Beta\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| {
        s.open_from_nav(&alpha, window, cx);
        s.open_from_nav(&beta, window, cx);
        s.open_from_nav(&alpha, window, cx);
    });
    store::vault::refuse_writes(&root.join("Alpha.md"), true);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input(" UNSAVED CHANGES");
    let editor = shell.read_with(cx, |s, _| s.pane().editor.clone());
    assert!(shell.read_with(cx, |s, _| s.pane().dirty));
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::Soon), "typed, not written yet");
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(fs::read_to_string(&alpha).unwrap(), original);
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::No), "the status line says it failed");
    shell.read_with(cx, |s, cx| {
        assert!(s.panes.iter().any(|p| p.editor == editor), "the editor holding unsaved text was discarded");
        assert_eq!(s.pane().editor, editor);
        assert!(s.pane().dirty);
        assert_eq!(editor.read(cx).text(), format!("{original} UNSAVED CHANGES"));
        assert!(s.toasts.iter().any(|t| t.tone == Tone::Failed && t.text.contains("Alpha")));
        assert!(s.closed.is_empty());
    });
    cx.simulate_keystrokes("secondary-z");
    assert_ne!(editor.read_with(cx, |e, _| e.text().to_string()), format!("{original} UNSAVED CHANGES"));
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::Soon), "a new edit will be tried again");
    cx.simulate_keystrokes("secondary-shift-z");
    store::vault::refuse_writes(&root.join("Alpha.md"), false);
    cx.simulate_keystrokes("secondary-w");
    assert_eq!(fs::read_to_string(&alpha).unwrap(), format!("{original} UNSAVED CHANGES"));
    assert!(!shell.read_with(cx, |s, _| s.panes.iter().any(|p| p.editor == editor)));
    cx.simulate_keystrokes("secondary-alt-t");
    assert_eq!(
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()),
        format!("{original} UNSAVED CHANGES")
    );
}

#[gpui::test]
fn tabs_close_in_bulk_from_their_menu(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-bulk");
    let note = |name: &str| root.join(format!("{name}.md"));
    for name in ["Alpha", "Beta", "Gamma", "Delta"] {
        fs::write(note(name), format!("# {name}\n\n")).unwrap();
    }
    let csv = root.join("Données.csv");
    fs::write(&csv, "a,b\n1,2\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    let open = |cx: &mut gpui::VisualTestContext, path: &Path| {
        shell.update_in(cx, |s, window, cx| s.open(path, window, cx));
        cx.run_until_parked();
    };
    for name in ["Alpha", "Beta", "Gamma"] {
        open(cx, &note(name));
    }
    open(cx, &csv);
    shell.update_in(cx, |s, window, cx| s.tool_as_tab(window, cx));
    cx.run_until_parked();
    let names = |cx: &mut gpui::VisualTestContext, group: usize| shell.read_with(cx, |s, cx| s.tab_labels(group, cx));
    assert_eq!(names(cx, 0), vec!["Alpha", "Beta", "Gamma", "Données", "Graphe"]);
    let right_click = |cx: &mut gpui::VisualTestContext, tab: usize| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let at = cx.debug_bounds(leak(format!("tab-{tab}"))).unwrap().center();
        cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Right,
            position: at,
            modifiers: gpui::Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button: MouseButton::Right,
            position: at,
            modifiers: gpui::Modifiers::none(),
            click_count: 1,
        });
        cx.run_until_parked();
    };
    let menu = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().iter().map(|(label, _)| *label).collect::<Vec<_>>())
    };

    let beta = shell.read_with(cx, |s, _| s.groups[0].tabs[1]);
    let shown = shell.read_with(cx, |s, _| s.active);
    right_click(cx, beta);
    assert_eq!(menu(cx), vec!["Fermer", "Fermer les autres onglets", "Fermer tous les onglets de ce volet"]);
    assert_eq!(shell.read_with(cx, |s, _| s.active), shown);
    cx.simulate_keystrokes("escape");
    assert!(shell.read_with(cx, |s, _| s.menu.is_none()));
    assert_eq!(names(cx, 0).len(), 5);

    right_click(cx, beta);
    let at = cx.debug_bounds("menu-entry-Fermer les autres onglets").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(names(cx, 0), vec!["Beta"]);
    shell.update_in(cx, |s, window, cx| {
        assert_eq!(s.pane().path.as_deref(), Some(note("Beta").as_path()));
        assert!(s.pane().editor.focus_handle(cx).is_focused(window));
    });
    assert!(csv.is_file() && note("Alpha").is_file() && note("Gamma").is_file(), "closing never deletes");
    cx.simulate_keystrokes("secondary-alt-t");
    assert_eq!(names(cx, 0), vec!["Beta", "Données"]);

    shell.update_in(cx, |s, window, cx| {
        s.add_pane(Side::Right, window, cx);
    });
    open(cx, &note("Delta"));
    let first = shell.read_with(cx, |s, _| s.groups[0].tabs[0]);
    right_click(cx, first);
    cx.simulate_keystrokes("down down down enter");
    cx.run_until_parked();
    shell.read_with(cx, |s, _| {
        assert_eq!(s.groups.len(), 1);
        assert_eq!(s.panes[s.groups[0].tabs[0]].path.as_deref(), Some(note("Delta").as_path()));
        assert_eq!(s.active, s.groups[0].tabs[0]);
    });

    open(cx, &note("Alpha"));
    store::vault::refuse_writes(&root.join("Alpha.md"), true);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("non enregistré");
    let editor = shell.read_with(cx, |s, _| s.pane().editor.clone());
    cx.simulate_keystrokes("secondary-n");
    cx.simulate_input("# Brouillon\n\ntexte");
    cx.simulate_keystrokes("secondary-n");
    shell.update_in(cx, |s, window, cx| {
        s.add_pane(Side::Right, window, cx);
    });
    open(cx, &note("Gamma"));
    store::vault::refuse_writes(&root.join("Gamma.md"), true);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("aussi");
    let gamma = shell.read_with(cx, |s, _| s.pane().editor.clone());
    let files = |root: &Path| {
        fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| !n.to_string_lossy().starts_with('.'))
            .collect::<std::collections::BTreeSet<_>>()
    };
    let before = files(&root);
    cx.dispatch_action(CloseAllFiles);
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| {
        assert_eq!(
            (s.panes.len(), s.groups.len()),
            (2, 2),
            "{:?}",
            s.panes.iter().map(|p| p.path.clone()).collect::<Vec<_>>()
        );
        assert!(s.panes.iter().any(|p| p.editor == gamma && p.dirty));
        assert_eq!(s.pane().editor, editor);
        assert!(editor.read(cx).text().ends_with("non enregistré"));
        assert!(editor.focus_handle(cx).is_focused(window));
        assert!(s.toasts.iter().any(|t| t.tone == Tone::Failed && t.text.contains("Alpha")));
    });
    assert!(root.join("Brouillon.md").is_file());
    assert_eq!(files(&root), before, "closing neither deletes nor adds a file");

    store::vault::refuse_writes(&root.join("Alpha.md"), false);
    store::vault::refuse_writes(&root.join("Gamma.md"), false);
    cx.dispatch_action(CloseAllFiles);
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| {
        assert_eq!((s.panes.len(), s.groups.len()), (1, 1));
        assert!(s.pane().path.is_none() && s.pane().file().is_none() && s.pane().tool().is_none());
        assert!(s.pane().editor.read(cx).text().is_empty());
    });
    assert!(fs::read_to_string(note("Alpha")).unwrap().ends_with("non enregistré"));
    assert!(fs::read_to_string(note("Gamma")).unwrap().ends_with("aussi"));
    assert_eq!(files(&root), before);
    cx.dispatch_action(CloseAllFiles);
    assert_eq!(shell.read_with(cx, |s, _| s.panes.len()), 1);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let recent = vec![note("Gamma")];
    let (again, cx2) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), recent, window, cx));
    cx2.run_until_parked();
    again.read_with(cx2, |s, cx| {
        assert_eq!(s.panes.len(), 1);
        assert!(s.pane().path.is_none() && s.pane().editor.read(cx).text().is_empty());
    });
    cx.simulate_keystrokes("secondary-alt-t");
    assert!(shell.read_with(cx, |s, _| s.pane().path.is_some()));

    for n in 0..30 {
        fs::create_dir_all(root.join(format!("d{n}"))).unwrap();
        fs::write(root.join(format!("d{n}/Un nom de note très long, répété partout.md")), "x").unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    for n in 0..30 {
        open(cx, &root.join(format!("d{n}/Un nom de note très long, répété partout.md")));
    }
    let kept = shell.read_with(cx, |s, _| s.groups[0].tabs[15]);
    let path = shell.read_with(cx, |s, _| s.panes[kept].path.clone());
    shell.update_in(cx, |s, window, cx| s.close_other_tabs(kept, window, cx));
    shell.read_with(cx, |s, _| assert_eq!((s.panes.len(), s.pane().path.clone()), (1, path)));
}

#[gpui::test]
fn bulk_close_writes_pending_tables_and_diagrams(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-bulk-kinds");
    let anchor = root.join("Ancre.md");
    fs::write(&anchor, "# Ancre\n").unwrap();
    let image = root.join("Photo.png");
    fs::write(&image, super::enlarge::png(4, 4)).unwrap();
    let csv = root.join("Données.csv");
    fs::write(&csv, "a,b\n1,2\n").unwrap();
    let drawing = root.join("Schéma.svg");
    fs::write(&drawing, Diagram::blank().to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    let open = |cx: &mut gpui::VisualTestContext, path: &Path| {
        shell.update_in(cx, |s, window, cx| s.open(path, window, cx));
        cx.run_until_parked();
    };
    for path in [&anchor, &image] {
        open(cx, path);
    }
    let block = root.join("Schéma.svg");
    store::vault::refuse_writes(&block, true);
    open(cx, &drawing);
    let canvas = shell.read_with(cx, |s, _| s.pane().drawing().cloned().unwrap());
    let draw = |cx: &mut gpui::VisualTestContext| {
        cx.simulate_input("r");
        let (from, to) = canvas.read_with(cx, |c, _| (c.spot(0., 0.), c.spot(120., 60.)));
        cx.simulate_mouse_down(from, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_move(to, MouseButton::Left, gpui::Modifiers::none());
        cx.simulate_mouse_up(to, MouseButton::Left, gpui::Modifiers::none());
    };
    draw(cx);
    assert!(shell.read_with(cx, |s, _| s.pane().canvas_dirty));
    open(cx, &csv);
    cx.simulate_input("modifié");
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)), vec!["Ancre", "Photo", "Schéma", "Données"]);

    cx.dispatch_action(CloseAllFiles);
    cx.run_until_parked();
    assert!(fs::read_to_string(&csv).unwrap().contains("modifié"));
    shell.read_with(cx, |s, _| {
        assert_eq!(s.panes.len(), 1);
        assert_eq!(s.pane().drawing(), Some(&canvas));
        assert!(s.pane().canvas_dirty && s.told(Tone::Failed, "Schéma.svg"));
    });
    assert_eq!(canvas.read_with(cx, |c, _| c.diagram().shapes.len()), 1);

    store::vault::refuse_writes(&block, false);
    cx.dispatch_action(CloseAllFiles);
    cx.run_until_parked();
    assert_eq!(Diagram::from_svg(&fs::read_to_string(&drawing).unwrap()).unwrap().shapes.len(), 1);
    shell.read_with(cx, |s, cx| {
        assert_eq!(s.panes.len(), 1);
        assert!(s.pane().path.is_none() && s.pane().file().is_none() && s.pane().editor.read(cx).text().is_empty());
    });
    assert!(anchor.is_file() && image.is_file() && csv.is_file() && drawing.is_file());
    cx.simulate_keystrokes("secondary-alt-t secondary-alt-t secondary-alt-t");
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, cx| s.tab_labels(0, cx)), vec!["Schéma", "Données", "Photo"]);
    assert!(shell.read_with(cx, |s, _| matches!(s.pane().file().map(|f| &f.kind), Some(FileKind::Image))));
}

#[gpui::test]
fn opening_an_attachment_keeps_the_tab_shown(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-attachment");
    for name in ["Alpha", "Beta", "Gamma"] {
        fs::write(root.join(format!("{name}.md")), format!("# {name}\n\n[[rapport.pdf]]\n")).unwrap();
    }
    fs::write(root.join("rapport.pdf"), "%PDF").unwrap();
    fs::write(root.join("Illisible.md"), [0xff, 0xfe, 0x00]).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    for name in ["Alpha", "Beta", "Gamma"] {
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join(format!("{name}.md")), window, cx));
    }
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Beta.md"), window, cx));
    let shown = |cx: &mut gpui::VisualTestContext| {
        settle(cx);
        shell.read_with(cx, |s, _| (s.pane().path.clone(), s.panes.len()))
    };
    let beta = (Some(root.join("Beta.md")), 3);
    assert_eq!(shown(cx), beta);
    shell.update_in(cx, |s, window, cx| s.follow(&Link::Wiki("rapport.pdf".into()), window, cx));
    assert_eq!(shell.read_with(cx, |s, _| s.opened.len()), 1);
    assert_eq!(shown(cx), beta, "after the PDF");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Illisible.md"), window, cx));
    assert_eq!(shown(cx), beta, "after the file that cannot be read");
}

#[gpui::test]
fn a_file_made_from_the_graph_is_shown(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "tabs-tool-made");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    cx.simulate_resize(size(px(1360.), px(860.)));
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    for list in [false, true] {
        super::library::click("nav-graph", cx);
        assert_eq!(shell.read_with(cx, |s, _| s.pane().tool()), Some(nav::Mode::Graph));
        shell.update_in(cx, |s, window, cx| match list {
            true => s.create_library_list(window, cx),
            false => s.add_diagram(&root, "Schéma", logic::diagram::Diagram::blank(), window, cx),
        });
        settle(cx);
        shell.read_with(cx, |s, _| {
            assert_eq!((s.pane().list_view().is_some(), s.pane().drawing().is_some()), (list, !list));
            assert_eq!(s.pane().tool(), None, "list {list}: the graph still covers what was made");
            assert!(s.panes.iter().any(|pane| pane.tool() == Some(nav::Mode::Graph)), "the graph went");
        });
    }
}
