use super::*;
use crate::views::nav::{Mode, Panel};

const PLACES: [&str; 5] = ["nav-library", "nav-inbox", "nav-tree", "nav-calendar", "nav-graph"];
const STRIP: [&str; 7] = ["nav-new", "nav-recent", "nav-tags", "nav-links", "nav-find", "nav-trash", "nav-settings"];

fn click(cx: &mut gpui::VisualTestContext, id: &'static str) {
    settle(cx);
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    settle(cx);
}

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

#[gpui::test]
fn the_same_button_folds_and_unfolds_the_panel_under_a_logo_that_stays(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "places-toggle");
    for (width, height) in [(1360., 860.), (860., 480.), (360., 240.)] {
        cx.simulate_resize(size(px(width), px(height)));
        settle(cx);
        let what = format!("{width}x{height}");
        let open = cx.debug_bounds("rail-logo").unwrap();
        click(cx, "nav-hide");
        assert_eq!(shell.read_with(cx, |s, _| s.nav.panel()), Panel::Rail, "{what}");
        let folded = cx.debug_bounds("rail-logo").unwrap();
        assert_eq!((folded.top(), folded.bottom()), (open.top(), open.bottom()), "{what}: the logo keeps its height");
        let (logo, toggle, next) = (
            cx.debug_bounds("nav-commands").unwrap(),
            cx.debug_bounds("nav-hide").unwrap(),
            cx.debug_bounds("nav-back").unwrap(),
        );
        assert!(
            toggle.top() >= logo.bottom() && toggle.top() - logo.bottom() <= px(12.),
            "{what}: {logo:?} {toggle:?}"
        );
        assert!(toggle.bottom() <= next.top() && toggle.bottom() <= px(height), "{what}: {toggle:?} {next:?}");
        assert_eq!(toggle.center().x, logo.center().x, "{what}");
        click(cx, "nav-hide");
        assert_eq!(shell.read_with(cx, |s, _| s.nav.panel()), Panel::Split, "{what}");
    }
}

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
            let hide = cx.debug_bounds("nav-hide").unwrap();
            assert!(hide.left() >= column.left() && hide.right() <= column.right(), "{what}: {hide:?} {column:?}");
        }
    }
}

#[gpui::test]
fn the_sheet_holds_its_tabs_and_its_status_line(cx: &mut TestAppContext) {
    let root = TempDir::new("status-line");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let note = root.join("One.md");
    fs::write(&note, "# One\n\nTwo words\n").unwrap();
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), vec![note.clone()], window, cx));
    cx.run_until_parked();
    fold_panel(&shell, cx);
    for width in [420., 860., 1600.] {
        cx.simulate_resize(size(px(width), px(600.)));
        cx.run_until_parked();
        let at = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            cx.debug_bounds(name).unwrap_or_else(|| panic!("{width}: {name}"))
        };
        let (sheet, tabs, page, line) = (at(cx, "sheet-0"), at(cx, "tabs-0"), at(cx, "pane-0"), at(cx, "status-0"));
        assert_eq!((tabs.top(), line.bottom()), (sheet.top(), sheet.bottom()), "{width}");
        assert_eq!((tabs.bottom(), page.bottom()), (page.top(), line.top()), "{width}");
        for name in ["saved", "counts", "copy-all"] {
            let part = at(cx, name);
            assert!(part.top() >= line.top() && part.bottom() <= line.bottom(), "{width}: {name} {part:?} {line:?}");
        }
        assert!(at(cx, "saved").right() <= at(cx, "counts").left(), "{width}");
        assert!(at(cx, "counts").right() <= at(cx, "copy-all").left(), "{width}");
    }
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::Yes));
    cx.simulate_input("x");
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::Soon));
    cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    cx.run_until_parked();
    assert_eq!(shell.read_with(cx, |s, _| s.saved()), Some(status::Saved::Yes));
}

#[gpui::test]
fn the_graph_fades_only_around_a_note_that_has_links(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "places-graph");
    for (name, text) in [("Alone", "# Alone\n"), ("One", "[[Two]]\n"), ("Two", "# Two\n")] {
        fs::write(root.join(format!("{name}.md")), text).unwrap();
    }
    cx.simulate_resize(size(px(1360.), px(860.)));
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    for (name, fades) in [("Alone", false), ("One", true)] {
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join(format!("{name}.md")), window, cx));
        settle(cx);
        click(cx, "nav-graph");
        let from = shell.read_with(cx, |s, cx| s.graph.read(cx).lit_from());
        assert_eq!(from.is_some(), fades, "{name}");
    }
}
