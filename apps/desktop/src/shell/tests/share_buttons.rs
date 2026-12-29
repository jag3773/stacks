//! The export button of a table and of the SVG viewer: its menu opens under it, for the document it belongs to.

use super::*;
use crate::views::viewer::Source;

type Cx = gpui::VisualTestContext;

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="120"><rect width="240" height="120" fill="#3875c9"/></svg>"##;

/// The files the tests open, in a window with its panel folded.
fn files_of<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TempDir, Entity<Shell>, &'a mut Cx, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::write(root.join("Table.csv"), "a,b\n1,2\n").unwrap();
    fs::write(root.join("Plan.svg"), SVG).unwrap();
    fs::write(root.join("Note.md"), "![](Plan.svg)\n").unwrap();
    fs::write(root.join("Autre.md"), "# Autre\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    fold_panel(&shell, cx);
    (root, shell, cx, config)
}

/// Clicks `button`: a menu that starts with `first` opens under it, in the window. Escape closes it.
fn opens_under(shell: &Entity<Shell>, button: &'static str, first: &str, what: &str, cx: &mut Cx) -> Bounds<Pixels> {
    settle(cx);
    let at = cx.debug_bounds(button).unwrap_or_else(|| panic!("{what}: no {button}"));
    cx.simulate_click(at.center(), gpui::Modifiers::none());
    settle(cx);
    let labels = shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
    assert_eq!(labels.first(), Some(&first), "{what}: {labels:?}");
    let (menu, window) = (cx.debug_bounds("menu").unwrap(), cx.update(|window, _| window.viewport_size()));
    assert!(
        menu.left() >= px(0.) && menu.right() <= window.width && menu.top() >= px(0.) && menu.bottom() <= window.height,
        "{what}: {menu:?} is out of the window"
    );
    assert!(menu.left() <= at.right() && menu.right() >= at.left(), "{what}: {menu:?} for {at:?}");
    // Under the button, or just above it where the window has no room below.
    let gap = if menu.top() >= at.bottom() { menu.top() - at.bottom() } else { at.top() - menu.bottom() };
    assert!(gap >= px(0.) && gap <= px(12.), "{what}: {menu:?} for {at:?}");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.menu.is_none()), "{what}: Escape closes the menu");
    menu
}

/// Each view, what shows it, its button and the first line of its menu.
fn each(root: &Path) -> [(&'static str, PathBuf, Option<Source>, &'static str, &'static str); 3] {
    let plan = root.join("Plan.svg");
    [
        ("table", root.join("Table.csv"), None, "sheet-export", "Copier en… (tableau/sélection)"),
        ("svg", plan.clone(), None, "v-share", "Copier en SVG"),
        ("enlarged", root.join("Note.md"), Some(Source::File(plan, None)), "v-share", "Copier en SVG"),
    ]
}

fn show(shell: &Entity<Shell>, path: &Path, figure: Option<Source>, cx: &mut Cx) {
    shell.update_in(cx, |s, window, cx| {
        s.open(path, window, cx);
        if let Some(figure) = figure {
            s.show_figure(figure, window, cx);
        }
    });
    settle(cx);
}

#[gpui::test]
fn the_export_menu_opens_at_its_button(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = files_of(cx, "share-under");
    for (what, path, figure, button, first) in each(&root) {
        show(&shell, &path, figure, cx);
        for wide in [1600., 860., 420.] {
            cx.simulate_resize(size(px(wide), px(720.)));
            let clicked = opens_under(&shell, button, first, &format!("{what} at {wide}"), cx);
            // The shortcut opens the same menu, at the same place.
            cx.simulate_keystrokes("secondary-alt-e");
            settle(cx);
            assert_eq!(cx.debug_bounds("menu"), Some(clicked), "{what} at {wide}: from the keys");
            cx.simulate_keystrokes("escape");
        }
    }
}

/// A picture has its button in the status line of its pane.
#[gpui::test]
fn the_button_of_a_picture_acts_on_its_own_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = files_of(cx, "share-picture");
    fs::write(root.join("Photo.png"), super::enlarge::png(4, 4)).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1500.), px(800.)));
    show(&shell, &root.join("Photo.png"), None, cx);
    shell.update_in(cx, |s, window, cx| assert!(s.add_pane(Side::Right, window, cx)));
    // A table has no status line: the only such button is the picture's.
    show(&shell, &root.join("Table.csv"), None, cx);
    shell.update_in(cx, |s, window, cx| s.focus_pane(s.active, window, cx));
    settle(cx);
    let button = cx.debug_bounds("copy-all").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    settle(cx);
    let labels = shell.read_with(cx, |s, cx| s.menu_groups(cx).concat().iter().map(|e| e.0).collect::<Vec<_>>());
    assert_eq!(labels, ["Enregistrer une copie de l’image…"]);
    let menu = cx.debug_bounds("menu").unwrap();
    let x = button.center().x;
    assert!(menu.left() <= x && x <= menu.right(), "at the picture's button: {menu:?} for {button:?}");
}

/// In a split, the menu is that of the pane clicked, whatever pane has the keys.
#[gpui::test]
fn the_export_button_acts_on_its_own_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = files_of(cx, "share-split");
    cx.simulate_resize(size(px(1500.), px(800.)));
    for (what, path, figure, button, first) in each(&root) {
        for side in [Side::Right, Side::Left] {
            show(&shell, &path, figure.clone(), cx);
            shell.update_in(cx, |s, window, cx| {
                assert!(s.add_pane(side, window, cx));
                s.open_note(&root.join("Autre.md"), cx);
                window.focus(&s.pane().editor.focus_handle(cx), cx);
            });
            settle(cx);
            let other = root.join("Autre.md");
            assert_eq!(shell.read_with(cx, |s, _| s.pane().displayed_path().cloned()), Some(other.clone()));
            opens_under(&shell, button, first, &format!("{what}, a note at its {side:?}"), cx);
            assert_ne!(shell.read_with(cx, |s, _| s.pane().displayed_path().cloned()), Some(other.clone()), "{what}");
            shell.update_in(cx, |s, window, cx| {
                let note = s.panes.iter().position(|p| p.path.as_ref() == Some(&other)).unwrap();
                s.focus_pane(note, window, cx);
                s.close_pane(window, cx);
            });
            settle(cx);
        }
    }
}
