use super::*;
use platform::config;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) -> PathBuf {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    fs::write(root.join("Tagged.md"), "# Tagged\n\n#alpha\n").unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-t down right down");
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.nav.mode()), Mode::Tags);
    assert!(config::load(config::File::Layout).starts_with("tags split"));
    let (tagged, previewed) = shell.read_with(cx, |s, _| {
        let tag = s.notes.iter().flat_map(|n| n.tags.iter()).min().unwrap().clone();
        let has = |n: &&Note| n.tags.contains(&tag);
        (
            s.notes.iter().filter(has).count(),
            s.notes.iter().filter(has).any(|n| Some(&n.path) == s.pane().path.as_ref()),
        )
    });
    assert!(tagged > 0 && previewed);
    cx.simulate_keystrokes("up delete");
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && !s.told(Tone::Failed, "")));

    let was = shell.read_with(cx, |s, _| s.pane().path.clone()).unwrap();
    fs::write(root.join("Target.md"), "# Target\n").unwrap();
    fs::write(root.join("Source A.md"), "# Source A\n\nsee [[Target|the target]] here\n").unwrap();
    fs::write(root.join("Source B.md"), "# Source B\n\n| a | [[target]] |\n").unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&root.join("Target.md"), cx));
    cx.simulate_keystrokes("secondary-l");
    cx.run_until_parked();
    let rows = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| s.nav.rows().iter().map(|r| r.name.clone()).collect::<Vec<_>>())
    };
    assert_eq!(rows(cx), ["Source A", "Source B"]);
    assert!(config::load(config::File::Layout).starts_with("links split"));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().path.as_ref().is_some_and(|p| p.to_string_lossy().contains("Source"))));
    assert_eq!(rows(cx), ["Source A", "Source B"]);
    fs::write(root.join("Source B.md"), "# Source B\n").unwrap();
    j.settle(cx);
    assert_eq!(rows(cx), ["Source A"]);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.pane().path.as_deref() == Some(&*root.join("Source A.md"))));
    assert_eq!(rows(cx), ["Target"], "nothing links to it, and it links to one note");
    for name in ["Target.md", "Source A.md", "Source B.md"] {
        fs::remove_file(root.join(name)).unwrap();
    }

    let meta = "---\ntags: [project]\n# not a title\nsee: \"[[Paper]]\"\n---\n";
    fs::write(root.join("Paper.md"), format!("{meta}# Paper\n\ntext\n")).unwrap();
    fs::write(root.join("Pointer.md"), format!("{meta}# Pointer\n\n[[Paper]]\n")).unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&root.join("Paper.md"), cx));
    cx.run_until_parked();
    assert_eq!(
        (j.kind(cx, 0), j.kind(cx, meta.find("# not").unwrap())),
        (Some(markdown::Kind::Meta), Some(markdown::Kind::Meta))
    );
    assert_eq!(j.kind(cx, meta.len()), Some(markdown::Kind::Heading(1)));
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.jump(meta.len() + "# Paper".len(), false, cx)));
    cx.simulate_input(" 2");
    j.settle(cx);
    cx.simulate_keystrokes("down");
    let meta = meta.replace("[[Paper]]", "[[Paper 2]]");
    assert_eq!(fs::read_to_string(root.join("Paper 2.md")).unwrap(), format!("{meta}# Paper 2\n\ntext\n"));
    assert!(!root.join("Paper.md").exists());
    shell.update(cx, |s, cx| s.open_note(&root.join("Pointer.md"), cx));
    j.settle(cx);
    assert_eq!(fs::read_to_string(root.join("Pointer.md")).unwrap(), format!("{meta}# Pointer\n\n[[Paper 2]]\n"));
    fs::write(root.join("Tools.md"), "---\ntags:\n  - inyaml\naliases: [Stacks app]\n---\n# Tools\n").unwrap();
    j.settle(cx);
    assert!(shell.read_with(cx, |s, _| {
        s.notes.iter().any(|n| n.name == "Tools" && n.tags[..] == ["inyaml"] && n.aliases[..] == ["Stacks app"])
    }));
    let count = shell.read_with(cx, |s, _| s.notes.len());
    cx.simulate_keystrokes("secondary-end enter");
    cx.simulate_input("[[stacks a");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).ends_with("[[Stacks app]]"));
    shell.update_in(cx, |s, window, cx| s.open_wiki("stacks APP", window, cx));
    j.settle(cx);
    assert!(
        shell.read_with(cx, |s, _| s.pane().path.as_deref() == Some(&*root.join("Tools.md")) && s.notes.len() == count)
    );
    fs::remove_file(root.join("Tools.md")).unwrap();
    shell.update(cx, |s, cx| s.open_note(&root.join("Pointer.md"), cx));
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    j.settle(cx);
    for name in ["Paper 2.md", "Pointer.md"] {
        fs::remove_file(root.join(name)).unwrap();
    }
    j.settle(cx);

    fs::write(root.join("Flambé.md"), "# Flambé\n").unwrap();
    j.settle(cx);
    vault::trash(root, &root.join("Flambé.md")).unwrap();
    j.settle(cx);
    assert!(shell.read_with(cx, |s, _| s.notes.iter().all(|n| n.name != "Flambé")));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("restore from the trash");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("flam");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "Restored: Flambé.md")));
    j.settle(cx);
    assert!(root.join("Flambé.md").is_file() && !root.join(".trash/Flambé.md").exists());
    assert!(shell.read_with(cx, |s, _| s.notes.iter().any(|n| n.name == "Flambé") && s.toasts.is_empty()));
    fs::remove_file(root.join("Flambé.md")).unwrap();
    j.settle(cx);

    let here = shell.read_with(cx, |s, _| s.pane().path.clone().unwrap());
    fs::write(root.join("Zoo A.md"), "# Zoo A\n\nthe séance starts").unwrap();
    fs::write(root.join("Zoo B.md"), "# Zoo B\n\na séance, two Séances").unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&root.join("Zoo A.md"), cx));
    cx.simulate_keystrokes("secondary-r");
    cx.simulate_input("séance");
    cx.simulate_keystrokes("tab");
    cx.simulate_input("concert");
    cx.simulate_keystrokes("secondary-shift-enter");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    assert_eq!(fs::read_to_string(root.join("Zoo B.md")).unwrap(), "# Zoo B\n\na séance, two Séances");
    cx.simulate_keystrokes("enter");
    assert_eq!(fs::read_to_string(root.join("Zoo B.md")).unwrap(), "# Zoo B\n\na concert, two concerts");
    assert_eq!(text(cx), "# Zoo A\n\nthe concert starts");
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.told(Tone::Done, "Replaced: 3 · notes: 2")));
    cx.simulate_keystrokes("escape");
    fs::write(root.join("Zoo B.md"), "# Zoo B\n\nsomething else").unwrap();
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("undo the replacement");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "# Zoo A\n\nthe séance starts");
    assert_eq!(fs::read_to_string(root.join("Zoo B.md")).unwrap(), "# Zoo B\n\nsomething else");
    assert!(
        shell.read_with(cx, |s, _| { s.told(Tone::Done, "Notes restored: 1 · changed since, left as they are: 1") })
    );
    shell.update(cx, |s, cx| {
        s.toasts.clear();
        s.open_note(&here, cx)
    });
    fs::remove_file(root.join("Zoo A.md")).unwrap();
    fs::remove_file(root.join("Zoo B.md")).unwrap();
    j.settle(cx);

    fs::create_dir_all(root.join("Books")).unwrap();
    fs::write(root.join("Books/Dune.md"), "---\nauthor: Herbert\nscore: 9\n---\n# Dune\n").unwrap();
    fs::write(root.join("Books/Emma.md"), "---\nauthor: Austen\nscore: 10\n---\n# Emma\n\n#classic\n").unwrap();
    j.settle(cx);
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::List, Some(root.join("Books")), window, cx));
    cx.run_until_parked();
    let listed = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| {
            s.listed(cx).map(|of| (of.0.clone(), of.1.iter().map(|(_, cells)| cells[0].clone()).collect::<Vec<_>>()))
        })
    };
    assert_eq!(
        listed(cx),
        Some((vec!["Note".to_string(), "author".into(), "score".into()], vec!["Dune".to_string(), "Emma".into()]))
    );
    shell.update(cx, |s, cx| s.sort_listing(1, cx));
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    shell.update(cx, |s, cx| s.sort_listing(2, cx));
    shell.update(cx, |s, cx| s.sort_listing(2, cx));
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    cx.run_until_parked();
    cx.simulate_input("author:her");
    assert_eq!(listed(cx).unwrap().1, ["Dune"]);
    cx.simulate_keystrokes("escape");
    cx.simulate_input("aus");
    assert_eq!(listed(cx).unwrap().1, ["Emma"]);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    let cell = cx.debug_bounds("list-cell-1-2").unwrap().center();
    cx.simulate_click(cell, gpui::Modifiers::none());
    cx.simulate_keystrokes("backspace");
    cx.simulate_input("7.5");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(
        fs::read_to_string(root.join("Books/Dune.md")).unwrap(),
        "---\nauthor: Herbert\nscore: 7.5\n---\n# Dune\n"
    );
    assert_eq!(listed(cx).unwrap().1, ["Emma", "Dune"]);
    shell.update_in(cx, |s, window, cx| s.list_write(root.join("Books/Emma.md"), "author".into(), window, cx));
    cx.simulate_input(" Jane");
    cx.simulate_keystrokes("escape");
    assert!(fs::read_to_string(root.join("Books/Emma.md")).unwrap().contains("author: Austen\n"));
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::List, Some(PathBuf::from("#classic")), window, cx));
    assert_eq!(listed(cx).unwrap().1, ["Emma"]);
    shell.update(cx, |s, cx| s.open_note(&root.join("Books/Dune.md"), cx));
    assert!(shell.read_with(cx, |s, _| s.pane().listing().is_none()) && text(cx).ends_with("# Dune\n"));
    shell.update(cx, |s, cx| s.open_note(&here, cx));
    fs::remove_dir_all(root.join("Books")).unwrap();
    j.settle(cx);

    let before = shell.read_with(cx, |s, _| (s.pane().path.clone(), s.nav.mode(), s.nav.panel()));
    cx.simulate_keystrokes("secondary-shift-j");
    assert!(shell.read_with(cx, |s, _| s.nav.mode() == Mode::Calendar && s.nav.panel() != Panel::Rail));
    shell.update(cx, |s, _| s.nav.set_day((2026, 10, 30)));
    cx.simulate_keystrokes("right down pagedown");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.day()), (2026, 12, 7));
    cx.simulate_keystrokes("pageup pageup up enter");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.day()), (2026, 9, 30));
    assert_eq!(text(cx), "# 2026-09-30\n\n");
    let next = cx.debug_bounds("day-2026-10-1").unwrap();
    let inside = cx.debug_bounds("day-2026-9-30").unwrap();
    assert!(next.origin.y == inside.origin.y && next.origin.x > inside.origin.x);
    cx.simulate_click(next.center(), gpui::Modifiers::none());
    assert_eq!(shell.read_with(cx, |s, _| s.nav.day()), (2026, 10, 1));
    assert_eq!(text(cx), "# 2026-10-01\n\n");
    assert!(cx.debug_bounds("day-2026-9-27").is_some() && cx.debug_bounds("day-2026-10-31").is_some());
    assert!(cx.debug_bounds("day-2026-11-1").is_none());
    shell.update(cx, |s, cx| {
        s.show_panel(before.1, before.2, cx);
        s.open_note(before.0.as_ref().unwrap(), cx);
    });
    j.settle(cx);
    fs::remove_file(root.join("2026-09-30.md")).unwrap();
    let _ = fs::remove_file(root.join("2026-10-01.md"));
    j.settle(cx);

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("terminal");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.told(Tone::Failed, "$TERMINAL")));
    shell.update(cx, |s, _| s.toasts.clear());

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("quick capture");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.told(Tone::Info, "copied")));
    assert!(cx.read_from_clipboard().and_then(|item| item.text()).is_some_and(|text| text.ends_with(" --capture")));
    shell.update(cx, |s, _| s.toasts.clear());

    let out = root.with_file_name(format!("{}-backups", vault::stem(root)));
    fs::create_dir_all(&out).unwrap();
    shell.update(cx, |s, cx| s.backup_to(out.clone(), cx));
    cx.run_until_parked();
    let saved =
        fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let toasts = shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.clone()).collect::<Vec<_>>());
    assert!(saved.len() == 1 && saved[0].ends_with(&format!(" {}.tar.gz", date_name(today()))), "{saved:?} {toasts:?}");
    assert!(shell.read_with(cx, |s, _| !s.told(Tone::Failed, "")
        && !s.told(Tone::Busy, "")
        && s.told(Tone::Done, "Backup saved")
        && s.told(Tone::Done, &saved[0])));
    shell.update(cx, |s, cx| s.backup_to(root.join(".trash"), cx));
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "outside the vault")));
    shell.update(cx, |s, _| s.toasts.clear());
    fs::remove_dir_all(&out).unwrap();

    fs::write(root.join("Recipe.md"), "# Recipe\n\nflour\n\nsome Quinoa royal, quinoa\n").unwrap();
    fs::write(root.join("List.md"), "# List\n- quinoa\n").unwrap();
    j.settle(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("QUINOA");
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    j.settle(cx);
    let found = shell
        .read_with(cx, |s, cx| (s.pane().path.clone().unwrap(), s.pane().editor.read(cx).selected().to_lowercase()));
    assert!(found.0 == root.join("Recipe.md") || found.0 == root.join("List.md"), "{found:?}");
    assert_eq!(found.1, "quinoa");
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("quinoa r");
    cx.run_until_parked();
    cx.simulate_keystrokes("down enter");
    j.settle(cx);
    assert_eq!(
        shell.read_with(cx, |s, cx| (s.pane().path.clone().unwrap(), s.pane().editor.read(cx).selected().to_string())),
        (root.join("Recipe.md"), "Quinoa r".to_string())
    );
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    for name in ["Recipe.md", "List.md"] {
        fs::remove_file(root.join(name)).unwrap();
    }
    j.settle(cx);

    let day = date_name(today());
    cx.simulate_keystrokes("secondary-j");
    j.settle(cx);
    assert_eq!(fs::read_to_string(root.join(format!("{day}.md"))).unwrap(), format!("# {day}\n\n"));
    cx.simulate_input("seen on /date");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), format!("# {day}\n\nseen on {day}"));
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("today's note");
    cx.simulate_keystrokes("enter");
    j.settle(cx);
    assert_eq!(text(cx), format!("# {day}\n\nseen on {day}"));
    assert!(!root.join(format!("{day} 2.md")).exists());
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    fs::remove_file(root.join(format!("{day}.md"))).unwrap();
    j.settle(cx);
    shell.update(cx, |s, cx| s.open_note(&was, cx));
    j.settle(cx);
    cx.simulate_keystrokes("secondary-t");
    cx.run_until_parked();
    here
}
