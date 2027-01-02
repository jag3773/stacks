use super::*;
use logic::health::Kind;

type Cx = gpui::VisualTestContext;

fn click(cx: &mut Cx, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(leak(name.to_string())).unwrap_or_else(|| panic!("{name}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
}

fn counts(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<(Kind, usize)> {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.health_found().map(logic::health::counts).unwrap_or_default())
}

fn broken(shell: &Entity<Shell>, cx: &mut Cx) -> usize {
    counts(shell, cx).iter().find(|(kind, _)| *kind == Kind::BrokenLink).map_or(0, |(_, n)| *n)
}

fn dot(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    shell.update(cx, |s, cx| s.health_dot(cx));
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.health_dot.is_lit())
}

#[gpui::test]
fn the_palette_opens_before_the_links_are_counted(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "health-dot");
    assert!(!dot(&shell, cx));
    fs::write(root.join("Tuesday.md"), "# Tuesday\n\n[[Missing]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let lit = shell.update_in(cx, |s, window, cx| {
        s.show_palette(">", window, cx);
        s.health_dot.is_lit()
    });
    assert!(!lit, "counted while the palette opened");
    cx.run_until_parked();
    cx.simulate_input("health");
    cx.run_until_parked();
    let action = <crate::actions::VaultHealth as gpui::Action>::name_for_type();
    assert!(cx.debug_bounds(leak(format!("command-dot-{action}"))).is_some());
}

#[gpui::test]
fn the_vault_health_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-health");
    fs::write(root.join("Puddings.md"), "# Puddings\n\nTrifle\n").unwrap();
    fs::write(root.join("Monday.md"), "# Monday\n\n[[Pudings]] then [[Missing|café]]\n").unwrap();
    fs::write(root.join("Note.md"), "# Note\n\n[[Monday]] and [the report](docs/report.pdf)\n").unwrap();
    fs::write(root.join("Note (conflict 2026-10-09 pc).md"), "# Note\n\nanother version\n").unwrap();
    fs::write(root.join("Puddings (conflict 2026-10-10).md"), "# Puddings\n\nTrifle with apples\n").unwrap();
    fs::write(root.join("Album.md"), "# Album\n\n![](missing.png) [[Note]]\n").unwrap();
    fs::create_dir(root.join("img")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("img/décor.png"), b"png").unwrap();
    fs::write(root.join("docs/report.pdf"), b"pdf").unwrap();
    fs::write(root.join("Diagram.svg"), Diagram::default().to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Monday.md"), cx);
    });
    cx.run_until_parked();
    assert!(!dot(&shell, cx));
    fs::write(root.join("Tuesday.md"), "# Tuesday\n\n[[Pudings]] again\n[[pudings#Trifle]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    assert!(dot(&shell, cx));

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("vault health");
    cx.simulate_keystrokes("enter");
    let (tabs, shown) = shell.read_with(cx, |s, cx| (s.panes.len(), s.tab_name(s.active, cx)));
    assert_eq!((tabs, shown.as_str()), (2, "Vault health"));
    assert_eq!(counts(&shell, cx), [(Kind::BrokenLink, 5), (Kind::Conflict, 2), (Kind::Unused, 1), (Kind::Orphan, 2)]);
    assert!(!dot(&shell, cx));

    assert!(cx.debug_bounds("health-fix-BrokenLink-0-0").is_some());
    assert!(cx.debug_bounds("health-fix-BrokenLink-0-1").is_none());

    click(cx, "health-fix-BrokenLink-1-2");
    assert_eq!(fs::read_to_string(root.join("Monday.md")).unwrap(), "# Monday\n\n[[Puddings]] then [[Missing|café]]\n");
    let monday = shell.read_with(cx, |s, cx| {
        s.panes
            .iter()
            .find(|p| p.path.as_deref() == Some(&root.join("Monday.md")))
            .map(|p| p.editor.read(cx).text().to_string())
    });
    assert_eq!(monday.as_deref(), Some("# Monday\n\n[[Puddings]] then [[Missing|café]]\n"));
    assert_eq!(broken(&shell, cx), 4);

    click(cx, "health-fix-BrokenLink-1-2");
    assert_eq!(fs::read_to_string(root.join("Monday.md")).unwrap(), "# Monday\n\n[[Puddings]] then café\n");
    assert_eq!(broken(&shell, cx), 3);

    click(cx, "health-fix-all");
    assert_eq!(
        fs::read_to_string(root.join("Tuesday.md")).unwrap(),
        "# Tuesday\n\n[[Puddings]] again\n[[Puddings#Trifle]]\n"
    );
    assert_eq!(broken(&shell, cx), 1, "the picture");

    click(cx, "health-fix-Conflict-1-1");
    assert!(root.join(".trash/Puddings.md").is_file() && !root.join("Puddings (conflict 2026-10-10).md").exists());
    assert_eq!(fs::read_to_string(root.join("Puddings.md")).unwrap(), "# Puddings\n\nTrifle with apples\n");
    assert!(shell.read_with(cx, |s, _| {
        s.toasts.iter().all(|t| !matches!(&t.undo, Some(Undo::PutBack(_, to)) if *to == root.join("Puddings.md")))
    }));
    click(cx, "health-fix-Conflict-0-2");
    assert!(root.join(".trash/Note (conflict 2026-10-09 pc).md").is_file() && root.join("Note.md").is_file());
    click(cx, "health-fix-Unused-0-1");
    assert!(root.join(".trash/décor.png").is_file() && !root.join("img/décor.png").exists());
    fs::write(root.join("missing.png"), b"png").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    assert_eq!(counts(&shell, cx), []);
    shell.read_with(cx, |s, _| assert!(s.health_found().is_some_and(|f| f.is_empty()), "{:?}", s.health_found()));
    assert!(!dot(&shell, cx));
    shell.update_in(cx, |s, window, cx| {
        let monday = s.panes.iter().position(|p| p.path.as_deref() == Some(&root.join("Monday.md"))).unwrap();
        s.focus_pane(monday, window, cx);
    });
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()),
        "# Monday\n\n[[Puddings]] then [[Missing|café]]\n"
    );
}

#[gpui::test]
fn a_fixed_link_is_not_put_back_by_the_card_being_written(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "health-board");
    let board = |card: &str| format!("---\nkanban: true\n---\n# Project\n\n## One\n\n- [ ] {card}\n");
    let note = root.join("Project.md");
    fs::write(&note, board("see [[Pudings]]")).unwrap();
    fs::write(root.join("Puddings.md"), "# Puddings\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&note, window, cx);
        s.board_write(crate::views::kanban::Slot::Card(0, 0), window, cx);
    });
    settle(cx);
    cx.simulate_input(" !");
    shell.update_in(cx, |s, window, cx| {
        assert!(s.add_pane(Side::Right, window, cx));
        s.open_health(window, cx);
    });
    settle(cx);
    click(cx, "health-fix-all");
    shell.update_in(cx, |s, window, cx| {
        s.focus_group(0, window, cx);
        s.board_commit(false, window, cx);
        s.flush(cx);
    });
    assert_eq!(fs::read_to_string(&note).unwrap(), board("see [[Puddings]] !"));
}
