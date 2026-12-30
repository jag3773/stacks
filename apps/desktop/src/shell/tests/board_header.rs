use super::*;

/// The board's header (serif title, then "N open · M done") stays in its sheet and above the columns:
/// a long title without a space, 1,000 cards, at 420, 860 and 1,600 px and at zoom 11, 16 and 32.
#[gpui::test]
fn the_board_header_stays_above_the_columns(cx: &mut TestAppContext) {
    let root = TempDir::new("board-header");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let cards: String = (0..1000).map(|i| format!("- [{}] Carte {i}\n", if i % 3 == 0 { 'x' } else { ' ' })).collect();
    let big = root.join("Mille.md");
    fs::write(&big, format!("---\nkanban: true\n---\n# {}\n\n## Tout\n\n{cards}\n## Rien\n", "Titre".repeat(20)))
        .unwrap();
    let (shell, cx) = cx.add_window_view(|window, cx| {
        let mut shell = Shell::new(Some(root.clone()), vec![big.clone()], window, cx);
        shell.client = true;
        shell
    });
    fold_panel(&shell, cx);
    assert!(shell.read_with(cx, |s, cx| s.board_shown(cx)));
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
        for width in [420., 860., 1600.] {
            cx.simulate_resize(size(px(width), px(700.)));
            settle(cx);
            let what = format!("{width} px at zoom {zoom}");
            let (sheet, head, title, summary, column) = (
                cx.debug_bounds("pane-0").unwrap(),
                cx.debug_bounds("board-header").unwrap(),
                cx.debug_bounds("board-title").unwrap(),
                cx.debug_bounds("board-summary").unwrap(),
                cx.debug_bounds("column-0").unwrap(),
            );
            assert!(
                head.left() >= sheet.left() && head.right() <= sheet.right() + px(0.5),
                "{what}: header {head:?} leaves the sheet {sheet:?}"
            );
            assert!(
                title.right() <= summary.left() + px(0.5),
                "{what}: title {title:?} runs under the summary {summary:?}"
            );
            assert!(summary.right() <= sheet.right() + px(0.5), "{what}: summary {summary:?} leaves the sheet");
            assert!(head.bottom() <= column.top(), "{what}: header {head:?} overlaps the columns {column:?}");
            assert!(column.bottom() <= sheet.bottom(), "{what}: column {column:?} leaves the sheet");
        }
    }
}

/// The cards and the columns follow the size of the text.
#[gpui::test]
fn a_board_grows_with_the_text(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "board-zoom");
    let board = root.join("Projet.md");
    fs::write(&board, "---\nkanban: true\n---\n# Projet\n\n## Tout\n\n- [ ] Carte\n\n## Rien\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(860.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&board, window, cx));
    let sizes = |cx: &mut gpui::VisualTestContext| {
        settle(cx);
        let mut of = |name| cx.debug_bounds(name).unwrap().size;
        (of("card-0-0").height, of("column-title-0").height, of("column-0").width)
    };
    let small = sizes(cx);
    cx.simulate_keystrokes("secondary-= ".repeat(8).trim_end());
    let large = sizes(cx);
    let grown = shell.read_with(cx, |s, _| s.theme.ui) * 0.9;
    assert!(grown > 1.2);
    for (what, small, large) in [("card", small.0, large.0), ("title", small.1, large.1), ("column", small.2, large.2)]
    {
        assert!(large > small * grown, "{what}: {small:?} at 16, {large:?} at 24");
    }
}

/// A column goes with a click on its button, with its cards; Ctrl+Z brings it back.
#[gpui::test]
fn a_column_is_removed_with_the_mouse(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "board-remove");
    let board = root.join("Projet.md");
    let text = "---\nkanban: true\n---\n# Projet\n\n## Un\n\n- [ ] a\n\n## Deux\n\n- [ ] b\n\n## Trois\n";
    fs::write(&board, text).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1360.), px(860.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&board, window, cx));
    settle(cx);
    let now =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string());
    let remove = cx.debug_bounds("column-remove-1").expect("the button of the column").center();
    cx.simulate_click(remove, gpui::Modifiers::none());
    settle(cx);
    assert_eq!(now(cx), text.replace("## Deux\n\n- [ ] b\n\n", ""));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Done, "Colonne supprimée")));
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(now(cx), text);
}
