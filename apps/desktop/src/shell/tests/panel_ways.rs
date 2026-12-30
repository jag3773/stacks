//! The ways between the side panel and the page: what is asked for shows, and what the page shows stays.

use super::*;
use crate::views::nav::{Do, Menu, Mode, Panel};
use gpui::Modifiers;

type Cx = gpui::VisualTestContext;

fn click(cx: &mut Cx, id: &str) {
    settle(cx);
    let at = cx.debug_bounds(leak(id.to_string())).unwrap_or_else(|| panic!("{id}")).center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

fn shown(shell: &Entity<Shell>, cx: &mut Cx) -> Option<PathBuf> {
    settle(cx);
    shell.read_with(cx, |s, _| s.pane().displayed_path().cloned())
}

/// A vault with notes, one linked to the other, and a file of each kind that is no note.
fn vault<'a>(cx: &'a mut TestAppContext, name: &str) -> (TempDir, Entity<Shell>, &'a mut Cx, config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::create_dir(root.join("Sub")).unwrap();
    for (file, text) in [
        ("Alpha.md", "# Alpha\n\n[[Beta]]\n"),
        ("Beta.md", "# Beta\n"),
        ("Table.csv", "a,b\n1,2\n"),
        ("Dot.svg", "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 9 9'><circle cx='4' cy='4' r='3'/></svg>"),
        ("List.base", "views:\n  - type: table\n    name: All\n"),
        ("Scan.pdf", "%PDF"),
    ] {
        fs::write(root.join(file), text).unwrap();
    }
    cx.simulate_resize(size(px(1360.), px(860.)));
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    (root, shell, cx, config)
}

/// Escape in the panel, its button and its shortcut give the keys back to the table, the picture or the list on
/// the page: none is closed for the empty note under it.
#[gpui::test]
fn leaving_the_panel_keeps_the_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-leave");
    for file in ["Table.csv", "Dot.svg", "List.base"] {
        let path = root.join(file);
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&path, window, cx));
        settle(cx);
        let kept = |how: &str, cx: &mut Cx| {
            assert_eq!(shown(&shell, cx).as_ref(), Some(&path), "{how} closes {file}");
            let keys = cx.update(|window, cx| shell.read(cx).tab_has_focus(shell.read(cx).active, window, cx));
            assert!(keys, "{how}: the keys go back to {file}");
        };
        cx.simulate_keystrokes("secondary-e escape");
        kept("Escape", cx);
        cx.simulate_keystrokes("secondary-e");
        click(cx, "nav-hide");
        kept("the button", cx);
        cx.simulate_keystrokes("secondary-e secondary-e");
        kept("the shortcut", cx);
        cx.simulate_keystrokes("secondary-alt-b");
    }
}

/// At the size of a first launch the right dock has no room: the button is not lit for nothing, and the links it is
/// asked for show under the tree.
#[gpui::test]
fn the_links_show_in_a_small_window_too(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-links");
    cx.simulate_resize(size(px(860.), px(720.)));
    shell.update(cx, |s, _| s.nav.restore(""));
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Beta.md"), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("dock-right").is_none());
    assert!(!shell.read_with(cx, |s, _| s.tool_shown(Mode::Links)), "lit, with nothing to see");
    click(cx, "nav-links");
    assert!(cx.debug_bounds("tool-links").is_some() && cx.debug_bounds("tool-tree").is_some());
    assert!(shell.read_with(cx, |s, _| s.tool_shown(Mode::Links)));
    click(cx, "nav-links");
    assert!(cx.debug_bounds("tool-links").is_none() && cx.debug_bounds("tool-tree").is_some());
}

/// So do the search of the vault, kept on the right, and a view added to the others with Shift: the keys never go to
/// a field that is not drawn.
#[gpui::test]
fn what_lives_on_the_right_shows_on_the_left_without_room(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-no-room");
    cx.simulate_resize(size(px(860.), px(720.)));
    let shift = Modifiers::shift();
    let shift_click = |cx: &mut Cx, id: &'static str| {
        settle(cx);
        let at = cx.debug_bounds(id).unwrap().center();
        cx.simulate_click(at, shift);
        settle(cx);
    };
    shell.update(cx, |s, _| s.nav.restore("tree right=links show=links"));
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Beta.md"), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("dock-right").is_none());
    shift_click(cx, "nav-links");
    assert!(cx.debug_bounds("tool-links").is_some() && cx.debug_bounds("tool-tree").is_some());
    shift_click(cx, "nav-links");
    assert!(cx.debug_bounds("tool-links").is_none() && cx.debug_bounds("tool-tree").is_some());
    shell.update(cx, |s, _| s.nav.restore("tree right=search"));
    settle(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    settle(cx);
    assert!(cx.debug_bounds("dock-right").is_none() && cx.debug_bounds("tool-search").is_some());
    cx.simulate_input("beta");
    cx.simulate_keystrokes("secondary-a secondary-c");
    assert_eq!(cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("beta"));
}

/// In the graph's tab a click selects a dot and a drag moves it: the page stays the graph.
#[gpui::test]
fn a_dot_of_the_graph_page_is_selected_and_dragged(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-graph");
    click(cx, "nav-graph");
    let beta = root.join("Beta.md");
    let spot = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.graph.read(cx).spot(&beta));
    let from = spot(cx);
    cx.simulate_click(from, Modifiers::none());
    settle(cx);
    let state = |cx: &mut Cx| shell.read_with(cx, |s, _| (s.pane().tool(), s.nav.sel().clone()));
    assert_eq!(state(cx), (Some(Mode::Graph), Some(beta.clone())));
    let (from, by) = (spot(cx), point(px(40.), px(30.)));
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from + by, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(from + by, MouseButton::Left, Modifiers::none());
    assert!((spot(cx).x - from.x - by.x).abs() < px(1.), "{:?} from {from:?}", spot(cx));
    assert_eq!(state(cx).0, Some(Mode::Graph));
}

/// « Notes » leads back to the note read last from the graph and from the library's list; one place is lit at a time.
#[gpui::test]
fn the_notes_come_back_from_the_graph_and_the_library(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-back");
    let alpha = root.join("Alpha.md");
    let lit = |cx: &mut Cx| shell.read_with(cx, |s, _| s.tool_lit());
    shell.update_in(cx, |s, window, cx| s.open(&alpha, window, cx));
    click(cx, "nav-graph");
    assert_eq!(lit(cx), None);
    click(cx, "nav-tree");
    assert_eq!((shown(&shell, cx), lit(cx)), (Some(alpha.clone()), Some(Mode::Tree)));
    shell.update_in(cx, |s, window, cx| s.create_library_list(window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.library_in_sight()));
    assert_eq!(lit(cx), None);
    click(cx, "nav-tree");
    assert_eq!((shown(&shell, cx), lit(cx)), (Some(alpha.clone()), Some(Mode::Tree)));
    // No tab has a note: the last one opens again.
    shell.update_in(cx, |s, window, cx| s.close_all_files(window, cx));
    click(cx, "nav-graph");
    click(cx, "nav-tree");
    assert_eq!(shown(&shell, cx), Some(alpha));
    // The calendar under the tree.
    shell.update_in(cx, |s, window, cx| s.stack_tool(Mode::Calendar, window, cx));
    settle(cx);
    assert!(cx.debug_bounds("tool-calendar").is_some() && cx.debug_bounds("tool-tree").is_some());
    assert_eq!(lit(cx), Some(Mode::Calendar));
}

/// The panel on the whole window gives the page its place back when something opens there.
#[gpui::test]
fn what_opens_is_seen_from_a_panel_on_the_whole_window(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-full");
    type Open = fn(&mut Shell, &mut Window, &mut Context<Shell>);
    let ways: [(&str, Open); 5] = [
        ("the settings", |s, window, cx| s.open_settings(None, window, cx)),
        ("a day", |s, window, cx| s.open_daily((2026, 3, 4), window, cx)),
        ("a list page", |s, window, cx| s.open_listing(s.vault.clone().unwrap(), window, cx)),
        ("the health page", |s, window, cx| s.open_health(window, cx)),
        ("the graph", |s, window, cx| s.tool_to_tab(Mode::Graph, window, cx)),
    ];
    let full = |cx: &mut Cx| {
        shell.update_in(cx, |s, window, cx| s.toggle_full(window, cx));
        assert_eq!(shell.read_with(cx, |s, _| s.nav.panel()), Panel::Full);
        settle(cx);
        assert!(cx.debug_bounds("pane-0").is_none());
    };
    for (what, open) in ways {
        full(cx);
        shell.update_in(cx, open);
        settle(cx);
        assert!(cx.debug_bounds("pane-0").is_some(), "{what} opens out of sight");
    }
    full(cx);
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("beta");
    cx.simulate_keystrokes("enter");
    assert_eq!(shown(&shell, cx), Some(root.join("Beta.md")));
    assert!(cx.debug_bounds("pane-0").is_some(), "a note of the palette opens out of sight");
}

/// The last tool of the panel opened as a tab: the button of the panel brings the tree, at the first press.
#[gpui::test]
fn the_panel_opens_on_the_tree_when_its_tool_went_to_a_tab(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = vault(cx, "ways-toggle");
    shell.update_in(cx, |s, window, cx| {
        s.show_nav(Mode::Calendar, false, window, cx);
        s.tool_to_tab(Mode::Calendar, window, cx);
    });
    settle(cx);
    assert!(cx.debug_bounds("nav-panel").is_none());
    for open in [true, false, true] {
        cx.simulate_keystrokes("secondary-alt-b");
        settle(cx);
        assert_eq!(cx.debug_bounds("tool-tree").is_some(), open);
    }
}

/// Another app opens an attachment: « Open to the side » is not offered for it, and makes no pane.
#[gpui::test]
fn an_attachment_makes_no_empty_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-attachment");
    let scan = root.join("Scan.pdf");
    let aside = |file: &str, cx: &mut Cx| {
        let menu = Menu::on_entry(point(px(60.), px(60.)), Some(root.join(file)));
        shell.update_in(cx, |s, window, cx| s.show_menu(menu, window, cx));
        settle(cx);
        let there = cx.debug_bounds("menu-entry-Ouvrir à côté").is_some();
        shell.update_in(cx, |s, window, cx| s.close_menu(window, cx));
        there
    };
    assert!(aside("Alpha.md", cx) && !aside("Scan.pdf", cx));
    shell.update_in(cx, |s, window, cx| s.menu_do(Do::OpenAside, Some(scan), window, cx));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| (s.groups.len(), s.panes.len())), (1, 1));
}

/// The menu of a tab opens again the one closed last, once there is one.
#[gpui::test]
fn the_menu_of_a_tab_reopens_the_one_closed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-reopen");
    for name in ["Alpha.md", "Beta.md"] {
        shell.update_in(cx, |s, window, cx| s.open(&root.join(name), window, cx));
    }
    let menu = |cx: &mut Cx| {
        settle(cx);
        let tab = shell.read_with(cx, |s, _| s.active);
        let at = cx.debug_bounds(leak(format!("tab-{tab}"))).unwrap().center();
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        settle(cx);
        cx.debug_bounds("menu-entry-Rouvrir l'onglet fermé").is_some()
    };
    assert!(!menu(cx), "nothing was closed");
    click(cx, "menu-entry-Fermer");
    assert_eq!(shown(&shell, cx), Some(root.join("Alpha.md")));
    assert!(menu(cx));
    click(cx, "menu-entry-Rouvrir l'onglet fermé");
    assert_eq!(shown(&shell, cx), Some(root.join("Beta.md")));
}

/// A file the app files by itself neither unfolds the tree nor takes the selection; a move that was asked for shows
/// where the file went.
#[gpui::test]
fn a_file_moved_by_the_app_leaves_the_tree_alone(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-moved");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Alpha.md"), window, cx));
    settle(cx);
    let tree = |cx: &mut Cx| {
        settle(cx);
        shell.read_with(cx, |s, _| (s.nav.open().contains(&root.join("Sub")), s.nav.sel().clone()))
    };
    let moved = |name: &str, cx: &mut Cx| {
        let (from, to) = (root.join(name), root.join("Sub").join(name));
        fs::rename(&from, &to).unwrap();
        shell.update(cx, |s, cx| s.relocate(&from, &to, false, cx));
    };
    moved("Beta.md", cx);
    assert_eq!(tree(cx), (false, Some(root.join("Alpha.md"))));
    // The open note itself: the selection keeps to it, its folder stays shut.
    moved("Alpha.md", cx);
    assert_eq!(tree(cx), (false, Some(root.join("Sub/Alpha.md"))));
    shell.update(cx, |s, cx| s.move_all(&[root.join("Table.csv")], &root.join("Sub"), cx));
    settle(cx);
    watch(cx);
    assert_eq!(tree(cx), (true, Some(root.join("Sub/Table.csv"))));
}

/// A vault kept in git has one button more: the strip still holds in one row.
#[gpui::test]
fn the_strip_of_a_vault_that_syncs_is_one_row(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = vault(cx, "ways-strip");
    fs::create_dir(root.join(".git")).unwrap();
    shell.update(cx, |_, cx| cx.notify());
    settle(cx);
    let tops: Vec<_> =
        ["nav-new", "nav-recent", "nav-tags", "nav-links", "nav-find", "nav-trash", "nav-sync", "nav-settings"]
            .map(|id| cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}")).top())
            .to_vec();
    assert!(tops.iter().all(|top| *top == tops[0]), "{tops:?}");
}
