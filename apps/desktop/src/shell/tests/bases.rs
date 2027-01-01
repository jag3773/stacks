use super::properties::{Window, open};
use super::*;
use crate::views::base::ListView;

const BASE: &str = "views:\n  - name: All\n    order: [file.name, year, notes, status]\n";

pub(super) fn list(window: &mut Window, name: &str, base: &str) -> Entity<ListView> {
    let file = window.root.join(name);
    fs::write(&file, base).unwrap();
    window.shell.update(window.cx, |s, cx| s.rescan(cx));
    window.settle();
    window.shell.update_in(window.cx, |s, w, cx| s.open_from_nav(&file, w, cx));
    window.settle();
    window.shell.read_with(window.cx, |s, _| s.pane().list_view().cloned().expect("a list"))
}

fn drawn(window: &mut Window, list: &Entity<ListView>) -> Vec<String> {
    list.read_with(window.cx, |list, _| list.drawn())
}

#[gpui::test]
fn a_note_open_in_a_tab_is_rewritten_through_it(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-open", "---\nyear: 1998 # seen\n---\n# Folio\n");
    let end = w.text().len();
    let editor = w.shell.read_with(w.cx, |s, _| s.pane().editor.clone());
    editor.update_in(w.cx, |e, window, cx| {
        window.focus(&e.focus_handle(cx), cx);
        e.jump(end, false, cx);
    });
    w.typed("café");
    let list = list(&mut w, "B.base", BASE);
    assert_eq!(drawn(&mut w, &list), ["Andy Clark|||", "Annex|2000||read", "Folio|1998||"]);
    w.keys("end right f2");
    w.typed("2001");
    w.keys("enter");
    let wanted = "---\nyear: 2001 # seen\n---\n# Folio\ncafé";
    assert_eq!(fs::read_to_string(&w.note).unwrap(), wanted);
    assert_eq!(editor.read_with(w.cx, |e, _| e.text().to_string()), wanted);
    assert_eq!(drawn(&mut w, &list)[2], "Folio|2001||");
    w.keys("right right f2");
    w.typed("to read");
    w.keys("enter");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "---\nyear: 2001 # seen\nstatus: to read\n---\n# Folio\ncafé");
}

#[gpui::test]
fn what_is_typed_in_a_cell_is_kept_when_the_window_closes(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-close", "# Folio\n");
    list(&mut w, "B.base", BASE);
    w.keys("home down right f2");
    w.typed("1999");
    w.shell.update_in(w.cx, |s, window, cx| assert!(s.may_close_window(window, cx)));
    let kept = fs::read_to_string(w.root.join("Annex.md")).unwrap();
    assert_eq!(kept, "---\nstatus: read\nstation: west\nyear: 1999\n---\n# Annex\n");
}

#[gpui::test]
fn a_cell_that_cannot_be_written_says_so_and_changes_nothing(cx: &mut TestAppContext) {
    let several = "---\nyear: 3\nnotes: |\n  one\n  two\n---\n";
    let mut w = open(cx, "base-refused", "# Folio\n");
    fs::write(w.root.join("Block.md"), several).unwrap();
    let list = list(&mut w, "B.base", BASE);
    let said = |w: &mut Window| {
        w.shell.read_with(w.cx, |s, _| s.toasts.iter().map(|t| t.text.to_string()).collect::<Vec<_>>())
    };
    w.keys("home down down right right f2");
    assert!(said(&mut w).iter().any(|text| text.contains("several lines")), "{:?}", said(&mut w));
    w.keys("left f2");
    w.typed("4");
    let broken = "---\nyear: [3\n---\n";
    fs::write(w.root.join("Block.md"), broken).unwrap();
    w.keys("enter");
    assert_eq!(fs::read_to_string(w.root.join("Block.md")).unwrap(), broken);
    assert!(said(&mut w).iter().any(|text| text.contains("Not rewritten \"Block\"")), "{:?}", said(&mut w));
    assert!(drawn(&mut w, &list).iter().all(|row| !row.contains("|4|")), "the cell shows what the note holds");
}

#[gpui::test]
fn an_empty_cell_among_boxes_is_checked(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-boxes", "---\ndone: false\nmixed: true\n---\n# Folio\n");
    fs::write(w.root.join("Annex.md"), "---\nmixed: maybe\n---\n# Annex\n").unwrap();
    let base = "views:\n  - name: All\n    order: [file.name, done, empty, mixed]\n";
    let list = list(&mut w, "B.base", base);
    assert_eq!(drawn(&mut w, &list), ["Andy Clark|||", "Annex|||maybe", "Folio|false||true"]);
    let typing = |w: &mut Window| list.read_with(w.cx, |list, _| list.is_typing());
    w.click("base-cell-0-1");
    assert!(!typing(&mut w), "it is not a text");
    assert_eq!(drawn(&mut w, &list)[0], "Andy Clark|true||");
    let clark = w.root.join("Andy Clark.md");
    assert_eq!(fs::read_to_string(&clark).unwrap(), "---\ndone: true\n---\n# Andy Clark\n");
    w.click("base-cell-0-1");
    assert_eq!(fs::read_to_string(&clark).unwrap(), "---\ndone: false\n---\n# Andy Clark\n");
    w.keys("down f2");
    assert!(!typing(&mut w));
    assert_eq!(drawn(&mut w, &list)[1], "Annex|true||maybe");
    for cell in ["base-cell-0-2", "base-cell-0-3"] {
        w.click(cell);
        assert!(typing(&mut w), "{cell}");
        w.keys("escape");
    }
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "---\ndone: false\nmixed: true\n---\n# Folio\n");
}

#[gpui::test]
fn a_base_says_what_is_wrong_or_not_done(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-wrong", "---\nyear: 3\n---\n");
    let odd = "formulas: {age: 2026 - year}\nviews:\n  - {type: cards, name: A, filters: year.isOdd(), order: [file.name, formula.age]}\n";
    let shown = list(&mut w, "Odd.base", odd);
    assert!(w.cx.debug_bounds("base-notice").is_some());
    assert_eq!(drawn(&mut w, &shown).len(), 3, "the filter that is not known keeps every note");
    let file = w.root.join("Odd.base");
    fs::write(&file, "views: [").unwrap();
    watch(w.cx);
    w.settle();
    assert!(w.cx.debug_bounds("base-problem").is_some());
    fs::write(&file, "filters: year == 3\n").unwrap();
    watch(w.cx);
    w.settle();
    assert_eq!(drawn(&mut w, &shown), ["Folio"]);
    assert!(w.cx.debug_bounds("base-problem").is_none() && w.cx.debug_bounds("base-notice").is_none());
    w.typed("not found");
    assert!(w.cx.debug_bounds("base-empty").is_some());
    w.keys("enter down up end home f2 enter space shift-down secondary-a escape");
    assert_eq!(drawn(&mut w, &shown), ["Folio"]);
}

#[gpui::test]
fn a_new_base_lists_the_folder_and_follows_its_name(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-new", "# Folio\n");
    fs::create_dir(w.root.join("Readings")).unwrap();
    fs::write(w.root.join("Readings/One.md"), "---\nstatus: read\n---\n").unwrap();
    w.shell.update(w.cx, |s, cx| s.rescan(cx));
    w.settle();
    let inside = w.root.join("Readings/One.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&inside, window, cx));
    w.settle();
    w.cx.dispatch_action(NewBase);
    w.settle();
    let made = w.root.join("Readings/Readings.base");
    let text = fs::read_to_string(&made).unwrap();
    assert!(text.contains("file.inFolder") && text.contains("note.status"), "{text}");
    let list = w.shell.read_with(w.cx, |s, _| s.pane().list_view().cloned().expect("it opens"));
    let rows = drawn(&mut w, &list);
    assert!(rows.len() == 1 && rows[0].starts_with("One|") && rows[0].contains("read"), "{rows:?}");
    w.cx.dispatch_action(NewBase);
    w.settle();
    assert!(w.root.join("Readings/Readings 2.base").exists());
    assert_eq!(fs::read_to_string(&made).unwrap(), text);
}

#[gpui::test]
fn nothing_of_the_view_lies_over_the_rest_in_a_narrow_window(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-narrow", "# Folio\n");
    let base = "views:\n  - {name: All, order: [file.name]}\n  - {name: Later at the café, order: [file.name]}\n";
    list(&mut w, "B.base", base);
    w.keys("space");
    for wide in [420., 560., 860., 1360.] {
        w.cx.simulate_resize(gpui::size(px(wide), px(840.)));
        w.settle();
        let mut at = |name: &'static str| w.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        let (view, bar, filter) = (at("base"), at("base-bar"), at("base-filter"));
        assert!(bar.left() >= view.left() && bar.right() <= view.right(), "{wide}: {bar:?} in {view:?}");
        assert!(filter.left() >= view.left() && filter.right() <= view.right(), "{wide}: {filter:?} in {view:?}");
        for pill in ["base-view-0", "base-view-1"] {
            let pill = at(pill);
            assert!(!pill.intersects(&filter), "{wide}: {pill:?} under {filter:?}");
        }
    }
}

#[gpui::test]
fn the_link_copied_for_one_of_two_notes_of_a_name_leads_to_it(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-links", "# Folio\n");
    fs::create_dir(w.root.join("Past")).unwrap();
    fs::write(w.root.join("Past/Annex.md"), "# Annex\n").unwrap();
    list(&mut w, "B.base", "views: [{order: [file.name, file.folder]}]\n");
    w.keys("secondary-a");
    w.keys("secondary-c");
    let copied = w.cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    let mut links: Vec<&str> = copied.lines().collect();
    links.sort();
    assert_eq!(links, ["[[Andy Clark]]", "[[Annex]]", "[[Folio]]", "[[Past/Annex|Annex]]"]);
}

#[gpui::test]
fn a_selected_note_that_goes_leaves_the_count_of_the_bar(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-gone", "# Folio\n");
    let list = list(&mut w, "B.base", BASE);
    w.keys("secondary-a");
    assert_eq!(list.read_with(w.cx, |list, _| list.selected_count()), 3);
    fs::remove_file(w.root.join("Annex.md")).unwrap();
    watch(w.cx);
    w.settle();
    assert_eq!(list.read_with(w.cx, |list, _| list.selected_count()), 2);
}

#[gpui::test]
fn a_vertical_wheel_leaves_the_columns_where_they_are(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "base-wheel");
    for i in 0..60 {
        fs::write(root.join(format!("N{i}.md")), "---\na: 1\n---\n").unwrap();
    }
    let columns = "a, b, c, d, e, f, g, h, i, j, k, l";
    let base = root.join("B.base");
    fs::write(&base, format!("views:\n  - type: table\n    name: All\n    order: [file.name, {columns}]\n")).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(900.), px(600.)));
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&base, window, cx));
    settle(cx);
    let left = |cx: &mut gpui::VisualTestContext| cx.debug_bounds("base-head-0").unwrap().left();
    let (before, position) = (left(cx), cx.debug_bounds("base-table").unwrap().center());
    let mut turn = |x, y| {
        let delta = gpui::ScrollDelta::Lines(point(x, y));
        cx.simulate_event(gpui::ScrollEvent { position, delta, ..Default::default() });
        settle(cx);
        left(cx)
    };
    assert_eq!(turn(0., -3.), before, "the titles moved sideways");
    assert!(turn(-3., 0.) < before, "a sideways wheel still moves them");
}
