//! In a split, a button acts on the pane it is drawn in, whatever pane has the keys.

use super::*;

type Cx = gpui::VisualTestContext;

const BOARD: &str = "---\nkanban: true\n---\n# Projet\n\n## Un\n\n- [ ] a\n\n## Deux\n\n- [ ] b\n\n## Trois\n";
const OTHER: &str = "# Autre\n\ntexte\n";

/// Two panes: `left`, with `text`, and at its right the note `Autre`, which has the keys.
fn beside<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
    left: &str,
    text: &str,
) -> (TempDir, Entity<Shell>, &'a mut Cx, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::write(root.join(left), text).unwrap();
    fs::write(root.join("Autre.md"), OTHER).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1600.), px(900.)));
    fold_panel(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join(left), window, cx));
    settle(cx);
    split(&root, &shell, cx);
    (root, shell, cx, config)
}

/// The note `Autre` in a pane at the right, with the keys.
fn split(root: &Path, shell: &Entity<Shell>, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| {
        assert!(s.add_pane(Side::Right, window, cx));
        s.open_note(&root.join("Autre.md"), cx);
        s.focus_pane(s.active, window, cx);
    });
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| (s.groups.len(), s.group())), (2, 1));
}

fn click(name: &'static str, cx: &mut Cx) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
}

/// The text of the note shown in pane `group`.
fn text(shell: &Entity<Shell>, group: usize, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| s.panes[s.groups[group].shown].editor.read(cx).text().to_string())
}

#[gpui::test]
fn the_board_button_turns_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-board", "Projet.md", BOARD);
    for board in [false, true] {
        // The other note has the keys each time.
        shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
        settle(cx);
        click("board-toggle", cx);
        assert_eq!(cx.debug_bounds("column-0").is_some(), board, "the board of the left pane");
        assert_eq!(shell.read_with(cx, |s, _| s.group()), 0, "its pane has the keys");
        assert_eq!(text(&shell, 1, cx), OTHER);
    }
}

#[gpui::test]
fn the_comments_button_shows_those_of_its_note(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-comments", "Dit.md", "un {==mot==}{>>à revoir<<} ici\n");
    assert!(cx.debug_bounds("comments").is_none(), "the note with the keys has no comment");
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_some());
    // There, it closes them.
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_none());
    // Closed, and the keys elsewhere: it opens them.
    shell.update_in(cx, |s, window, cx| s.focus_group(1, window, cx));
    settle(cx);
    click("comments-toggle", cx);
    assert!(cx.debug_bounds("comments").is_some());
}

#[gpui::test]
fn a_column_goes_from_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-column", "Projet.md", BOARD);
    // The other pane has a board too, which must keep its columns.
    shell.update_in(cx, |s, _, cx| {
        s.pane().editor.update(cx, |e, cx| e.rewrite("---\nkanban: true\n---\n## A\n\n## B\n", cx))
    });
    settle(cx);
    let other = text(&shell, 1, cx);
    click("column-remove-2", cx);
    assert_eq!(text(&shell, 0, cx), BOARD.replace("## Trois\n", ""));
    assert_eq!(text(&shell, 1, cx), other);
}

#[gpui::test]
fn a_column_is_added_to_its_own_board(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = beside(cx, "own-new-column", "Projet.md", BOARD);
    click("column-add", cx);
    cx.simulate_input("Quatre");
    cx.simulate_keystrokes("enter");
    assert!(text(&shell, 0, cx).contains("## Quatre"), "{}", text(&shell, 0, cx));
    assert_eq!(text(&shell, 1, cx), OTHER);
}
