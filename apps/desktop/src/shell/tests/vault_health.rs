//! The vault health page: opened from the palette, it lists what is wrong in the vault by kind; a broken
//! link is relinked to the close name (in the open note, as one undo step) or loses its brackets, "Fix all"
//! relinks the others, an unused picture and a conflict copy go to the trash, or the copy takes the
//! original's place. The palette's command wears a dot when new broken links appear, and loses it once the
//! page is seen.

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

/// How many findings of each kind the page shows.
fn counts(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<(Kind, usize)> {
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.health_found().map(logic::health::counts).unwrap_or_default())
}

fn broken(shell: &Entity<Shell>, cx: &mut Cx) -> usize {
    counts(shell, cx).iter().find(|(kind, _)| *kind == Kind::BrokenLink).map_or(0, |(_, n)| *n)
}

/// Whether the command wears its dot, once the links are counted.
fn dot(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    shell.update(cx, |s, cx| s.health_dot(cx));
    cx.run_until_parked();
    shell.read_with(cx, |s, _| s.health_dot.is_lit())
}

/// The palette does not wait for the count, which goes through every link of the vault.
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
    // Then the palette on screen gets it.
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
    // A PDF linked by a plain Markdown link is used, not left over.
    fs::write(root.join("Note.md"), "# Note\n\n[[Lundi]] et [le rapport](docs/rapport.pdf)\n").unwrap();
    fs::write(root.join("Note (conflict 2026-10-09 pc).md"), "# Note\n\nautre version\n").unwrap();
    fs::write(root.join("Recettes (conflict 2026-10-10).md"), "# Recettes\n\nTarte aux pommes\n").unwrap();
    // A missing picture shown in Markdown is a broken link too; no button changes it.
    fs::write(root.join("Album.md"), "# Album\n\n![](absente.png) [[Note]]\n").unwrap();
    fs::create_dir(root.join("img")).unwrap();
    fs::create_dir(root.join("docs")).unwrap();
    fs::write(root.join("img/oubliée.png"), b"png").unwrap();
    fs::write(root.join("docs/rapport.pdf"), b"pdf").unwrap();
    // A Stacks diagram is a document of its own, opened from the tree: never unused.
    fs::write(root.join("Schéma.svg"), Diagram::default().to_svg(diagram::COLORS[0])).unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Lundi.md"), cx);
    });
    cx.run_until_parked();
    // The first look at the palette takes the broken links there as seen: no dot. A new one lights it.
    assert!(!dot(&shell, cx));
    fs::write(root.join("Mardi.md"), "# Mardi\n\n[[Recetes]] encore\n[[recetes#Tarte]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    assert!(dot(&shell, cx));

    // Palette › santé: the page opens in a tab of its own, beside the note, and lists by kind.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("santé");
    // The command is named by what was typed: it comes before « Créer « santé » », and Enter runs it.
    cx.simulate_keystrokes("enter");
    let (tabs, shown) = shell.read_with(cx, |s, cx| (s.panes.len(), s.tab_name(s.active, cx)));
    assert_eq!((tabs, shown.as_str()), (2, "Santé du coffre"));
    assert_eq!(
        counts(&shell, cx),
        // Recettes and Mardi are orphans; the conflict copies are listed once, as copies.
        [(Kind::BrokenLink, 5), (Kind::Conflict, 2), (Kind::Unused, 1), (Kind::Orphan, 2)]
    );
    // The page was looked at: the dot is out.
    assert!(!dot(&shell, cx));

    // The missing picture comes first: its note opens, and nothing else is offered.
    assert!(cx.debug_bounds("health-fix-BrokenLink-0-0").is_some());
    assert!(cx.debug_bounds("health-fix-BrokenLink-0-1").is_none());

    // Lundi's `[[Recetes]]`: relinked to « Recettes », the only close name. Lundi is open in the other tab:
    // the change goes through its editor, as one undo step, and is saved.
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

    // `[[Absente|à voir]]` has no close name: its brackets go, what it showed stays.
    click(cx, "health-fix-BrokenLink-1-2");
    assert_eq!(fs::read_to_string(root.join("Lundi.md")).unwrap(), "# Lundi\n\n[[Recettes]] puis à voir\n");
    assert_eq!(broken(&shell, cx), 3);

    // "Fix all" relinks Mardi's two spellings of `Recetes` at once, anchor kept; Mardi was not open: written on disk.
    click(cx, "health-fix-all");
    assert_eq!(
        fs::read_to_string(root.join("Mardi.md")).unwrap(),
        "# Mardi\n\n[[Recettes]] encore\n[[Recettes#Tarte]]\n"
    );
    assert_eq!(broken(&shell, cx), 1, "the picture");

    // Recettes' copy: kept, it takes the original's name and the original goes to the trash. The trash's
    // « Undo » would put the original back where the copy now is: that message does not offer it.
    click(cx, "health-fix-Conflict-1-1");
    assert!(root.join(".trash/Recettes.md").is_file() && !root.join("Recettes (conflict 2026-10-10).md").exists());
    assert_eq!(fs::read_to_string(root.join("Recettes.md")).unwrap(), "# Recettes\n\nTarte aux pommes\n");
    assert!(shell.read_with(cx, |s, _| {
        s.toasts.iter().all(|t| !matches!(&t.undo, Some(Undo::PutBack(_, to)) if *to == root.join("Recettes.md")))
    }));
    // Note's copy: keep the original, the copy goes to the trash. The unused picture too.
    click(cx, "health-fix-Conflict-0-2");
    assert!(root.join(".trash/Note (conflict 2026-10-09 pc).md").is_file() && root.join("Note.md").is_file());
    click(cx, "health-fix-Unused-0-1");
    assert!(root.join(".trash/oubliée.png").is_file() && !root.join("img/oubliée.png").exists());
    // Recettes, then Mardi, are linked now; the copy is gone.
    // The missing picture is put where its link looks for it: the row goes at the next scan.
    fs::write(root.join("absente.png"), b"png").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    assert_eq!(counts(&shell, cx), []);
    shell.read_with(cx, |s, _| assert!(s.health_found().is_some_and(|f| f.is_empty()), "{:?}", s.health_found()));
    // Nothing new since the page was seen: no dot.
    assert!(!dot(&shell, cx));
    // Each fix of the open note is one undo step there: undo brings the brackets back, and only them.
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

/// A card being written beside the page says what it said before the fix: written after it, it would undo it.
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
    // Back on the board: what is open there is written.
    shell.update_in(cx, |s, window, cx| {
        s.focus_group(0, window, cx);
        s.board_commit(false, window, cx);
        s.flush(cx);
    });
    assert_eq!(fs::read_to_string(&note).unwrap(), board("voir [[Recettes]] !"));
}
