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
    fs::write(root.join("Mardi.md"), "# Mardi\n\n[[Absente]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    let lit = shell.update_in(cx, |s, window, cx| {
        s.show_palette(">", window, cx);
        s.health_dot.is_lit()
    });
    assert!(!lit, "counted while the palette opened");
    cx.run_until_parked();
    cx.simulate_input("santé");
    cx.run_until_parked();
    let action = <crate::actions::VaultHealth as gpui::Action>::name_for_type();
    assert!(cx.debug_bounds(leak(format!("command-dot-{action}"))).is_some());
}

#[gpui::test]
fn the_vault_health_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-health");
    fs::write(root.join("Recettes.md"), "# Recettes\n\nTarte\n").unwrap();
    fs::write(root.join("Lundi.md"), "# Lundi\n\n[[Recetes]] puis [[Absente|à voir]]\n").unwrap();
    fs::write(root.join("Note.md"), "# Note\n\n[[Lundi]] et [le rapport](docs/rapport.pdf)\n").unwrap();
    fs::write(root.join("Note (conflict 2026-10-09 pc).md"), "# Note\n\nautre version\n").unwrap();
    fs::write(root.join("Recettes (conflict 2026-10-10).md"), "# Recettes\n\nTarte aux pommes\n").unwrap();
    fs::write(root.join("Album.md"), "# Album\n\n![](absente.png) [[Note]]\n").unwrap();
    fs::create_dir(root.join("img")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("img/oubliée.png"), b"png").unwrap();
    fs::write(root.join("docs/rapport.pdf"), b"pdf").unwrap();
    fs::write(root.join("Schéma.svg"), Diagram::default().to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Lundi.md"), cx);
    });
    cx.run_until_parked();
    assert!(!dot(&shell, cx));
    fs::write(root.join("Mardi.md"), "# Mardi\n\n[[Recetes]] encore\n[[recetes#Tarte]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    assert!(dot(&shell, cx));

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("santé");
    cx.simulate_keystrokes("enter");
    let (tabs, shown) = shell.read_with(cx, |s, cx| (s.panes.len(), s.tab_name(s.active, cx)));
    assert_eq!((tabs, shown.as_str()), (2, "Santé du coffre"));
    assert_eq!(counts(&shell, cx), [(Kind::BrokenLink, 5), (Kind::Conflict, 2), (Kind::Unused, 1), (Kind::Orphan, 2)]);
    assert!(!dot(&shell, cx));

    assert!(cx.debug_bounds("health-fix-BrokenLink-0-0").is_some());
    assert!(cx.debug_bounds("health-fix-BrokenLink-0-1").is_none());

    click(cx, "health-fix-BrokenLink-1-2");
    assert_eq!(fs::read_to_string(root.join("Lundi.md")).unwrap(), "# Lundi\n\n[[Recettes]] puis [[Absente|à voir]]\n");
    let lundi = shell.read_with(cx, |s, cx| {
        s.panes
            .iter()
            .find(|p| p.path.as_deref() == Some(&root.join("Lundi.md")))
            .map(|p| p.editor.read(cx).text().to_string())
    });
    assert_eq!(lundi.as_deref(), Some("# Lundi\n\n[[Recettes]] puis [[Absente|à voir]]\n"));
    assert_eq!(broken(&shell, cx), 4);

    click(cx, "health-fix-BrokenLink-1-2");
    assert_eq!(fs::read_to_string(root.join("Lundi.md")).unwrap(), "# Lundi\n\n[[Recettes]] puis à voir\n");
    assert_eq!(broken(&shell, cx), 3);

    click(cx, "health-fix-all");
    assert_eq!(
        fs::read_to_string(root.join("Mardi.md")).unwrap(),
        "# Mardi\n\n[[Recettes]] encore\n[[Recettes#Tarte]]\n"
    );
    assert_eq!(broken(&shell, cx), 1, "the picture");

    click(cx, "health-fix-Conflict-1-1");
    assert!(root.join(".trash/Recettes.md").is_file() && !root.join("Recettes (conflict 2026-10-10).md").exists());
    assert_eq!(fs::read_to_string(root.join("Recettes.md")).unwrap(), "# Recettes\n\nTarte aux pommes\n");
    assert!(shell.read_with(cx, |s, _| {
        s.toasts.iter().all(|t| !matches!(&t.undo, Some(Undo::PutBack(_, to)) if *to == root.join("Recettes.md")))
    }));
    click(cx, "health-fix-Conflict-0-2");
    assert!(root.join(".trash/Note (conflict 2026-10-09 pc).md").is_file() && root.join("Note.md").is_file());
    click(cx, "health-fix-Unused-0-1");
    assert!(root.join(".trash/oubliée.png").is_file() && !root.join("img/oubliée.png").exists());
    fs::write(root.join("absente.png"), b"png").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    assert_eq!(counts(&shell, cx), []);
    shell.read_with(cx, |s, _| assert!(s.health_found().is_some_and(|f| f.is_empty()), "{:?}", s.health_found()));
    assert!(!dot(&shell, cx));
    shell.update_in(cx, |s, window, cx| {
        let lundi = s.panes.iter().position(|p| p.path.as_deref() == Some(&root.join("Lundi.md"))).unwrap();
        s.focus_pane(lundi, window, cx);
    });
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(
        shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()),
        "# Lundi\n\n[[Recettes]] puis [[Absente|à voir]]\n"
    );
}

#[gpui::test]
fn a_fixed_link_is_not_put_back_by_the_card_being_written(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "health-board");
    let board = |card: &str| format!("---\nkanban: true\n---\n# Projet\n\n## Un\n\n- [ ] {card}\n");
    let note = root.join("Projet.md");
    fs::write(&note, board("voir [[Recetes]]")).unwrap();
    fs::write(root.join("Recettes.md"), "# Recettes\n").unwrap();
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
    assert_eq!(fs::read_to_string(&note).unwrap(), board("voir [[Recettes]] !"));
}
