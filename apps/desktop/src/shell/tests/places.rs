//! The side panel open beside the note: what a first launch shows, its places, its narrow and
//! short forms, and the way to fold it and back.

use super::*;
use crate::views::nav::{Mode, Panel};

/// The places, as the column lists them.
const PLACES: [&str; 3] = ["nav-tree", "nav-calendar", "nav-graph"];
/// What has no row stays in the strip at the bottom.
const STRIP: [&str; 7] = ["nav-new", "nav-recent", "nav-tags", "nav-links", "nav-find", "nav-trash", "nav-settings"];

fn click(cx: &mut gpui::VisualTestContext, id: &'static str) {
    settle(cx);
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
}

/// No layout saved: the panel is open, 248 px with its border, the head first, then the field, the
/// places with the number of notes, the tree, the strip; the field opens the palette.
#[gpui::test]
fn a_first_launch_shows_the_places_and_the_tree(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "places");
    for name in ["Alpha", "Beta", "Gamma"] {
        fs::write(root.join(format!("{name}.md")), format!("# {name}\n")).unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1360.), px(860.)));
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Tree, Panel::Split));
    assert_eq!(cx.debug_bounds("pane-0").unwrap().left(), px(248.));
    let mut above = px(0.);
    let order = ["nav-commands", "nav-search"].into_iter().chain(PLACES).chain(["nav-row-Alpha", "nav-strip"]);
    for id in order {
        let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        assert!(b.top() >= above && b.left() >= px(0.) && b.right() <= px(238.), "{id} {b:?} under {above:?}");
        above = b.bottom();
    }
    assert!(above <= px(850.), "the strip ends with the sheet: {above:?}");
    let strip = cx.debug_bounds("nav-strip").unwrap();
    for id in STRIP {
        let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        assert!(b.left() >= strip.left() && b.right() <= strip.right() && b.top() >= strip.top(), "{id} {b:?}");
    }
    assert!(cx.debug_bounds("nav-tree-count").is_some(), "the number of notes");
    assert!(cx.debug_bounds("nav-calendar-count").is_none(), "nothing to count there");
    click(cx, "nav-search");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the field opens the palette");
}

/// A place asked for twice stays; the graph takes the page and leaves the panel as it was; the tools
/// of the strip show in the panel.
#[gpui::test]
fn the_places_show_what_they_name(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "places-go");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1360.), px(860.)));
    for _ in 0..2 {
        click(cx, "nav-calendar");
        assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Calendar, Panel::Split));
    }
    click(cx, "nav-tags");
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Tags, Panel::Split));
    for _ in 0..2 {
        click(cx, "nav-tree");
        assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (Mode::Tree, Panel::Split));
    }
    for _ in 0..2 {
        click(cx, "nav-graph");
        assert_eq!(shell.read_with(cx, |s, _| s.pane().tool()), Some(Mode::Graph));
        assert_eq!(shell.read_with(cx, |s, _| s.dock_tools(false)), [Mode::Tree], "the tree keeps its place");
    }
    assert_eq!(shell.read_with(cx, |s, _| s.panes.iter().filter(|p| p.tool().is_some()).count()), 1);
}

/// The button folds the panel onto its rail, the keys bring it back and fold it again; the choice is saved.
#[gpui::test]
fn the_panel_folds_and_comes_back(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "places-fold");
    let panel = |cx: &mut gpui::VisualTestContext| {
        settle(cx);
        (shell.read_with(cx, |s, _| s.nav.panel()), config::load(config::File::Layout))
    };
    click(cx, "nav-hide");
    assert_eq!(panel(cx), (Panel::Rail, "tree rail 238 0\n".into()));
    assert!(cx.debug_bounds("nav-column").is_none() && cx.debug_bounds("nav-settings").is_some());
    cx.simulate_keystrokes("secondary-alt-b");
    assert_eq!(panel(cx), (Panel::Split, "tree split 238 0\n".into()));
    cx.simulate_keystrokes("secondary-alt-b");
    assert_eq!(panel(cx).0, Panel::Rail);
}

/// The smallest window, the smallest and the largest zoom: the tools keep a few rows, the strip stays
/// in sight, nothing is drawn over the note.
#[gpui::test]
fn the_column_fits_a_small_window(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "places-small");
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    for keys in ["secondary-0", &"secondary-- ".repeat(5), &"secondary-= ".repeat(21)] {
        cx.simulate_keystrokes(keys.trim_end());
        for (width, height) in [(360., 480.), (860., 480.), (860., 720.), (1600., 900.)] {
            cx.simulate_resize(size(px(width), px(height)));
            settle(cx);
            let what = format!("{width}x{height} {keys:.12}");
            let (column, pane) = (cx.debug_bounds("nav-column").unwrap(), cx.debug_bounds("pane-0").unwrap());
            let (tools, strip) = (cx.debug_bounds("nav-panel").unwrap(), cx.debug_bounds("nav-strip").unwrap());
            assert!(column.right() <= pane.left() && pane.size.width >= px(199.), "{what}: {column:?} {pane:?}");
            assert!(tools.size.height >= px(80.) && tools.bottom() <= strip.top(), "{what}: {tools:?} {strip:?}");
            assert!(strip.bottom() <= px(height), "{what}: {strip:?}");
        }
    }
}
