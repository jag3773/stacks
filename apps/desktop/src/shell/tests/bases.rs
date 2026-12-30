//! List views (`.base`): what the end-to-end chapter does not reach. Notes open in a tab, cells that cannot be
//! written, bases that cannot be read or ask too much, and new ones.

use super::properties::{Window, open};
use super::*;
use crate::views::base::ListView;

const BASE: &str = "views:\n  - name: Tout\n    order: [file.name, year, notes, statut]\n";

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
    let mut w = open(cx, "base-open", "---\nyear: 1998 # vu\n---\n# Fiche\n");
    // Words typed and not saved yet.
    let end = w.text().len();
    let editor = w.shell.read_with(w.cx, |s, _| s.pane().editor.clone());
    editor.update_in(w.cx, |e, window, cx| {
        window.focus(&e.focus_handle(cx), cx);
        e.jump(end, false, cx);
    });
    w.typed("tapé");
    let list = list(&mut w, "B.base", BASE);
    assert_eq!(drawn(&mut w, &list), ["Andy Clark|||", "Autre|2000||lu", "Fiche|1998||"]);
    w.keys("end right f2");
    w.typed("2001");
    w.keys("enter");
    let wanted = "---\nyear: 2001 # vu\n---\n# Fiche\ntapé";
    assert_eq!(fs::read_to_string(&w.note).unwrap(), wanted);
    assert_eq!(editor.read_with(w.cx, |e, _| e.text().to_string()), wanted);
    assert_eq!(drawn(&mut w, &list)[2], "Fiche|2001||");
    // A property the note did not have.
    w.keys("right right f2");
    w.typed("à lire");
    w.keys("enter");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "---\nyear: 2001 # vu\nstatut: à lire\n---\n# Fiche\ntapé");
}

#[gpui::test]
fn what_is_typed_in_a_cell_is_kept_when_the_window_closes(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-close", "# Fiche\n");
    list(&mut w, "B.base", BASE);
    w.keys("home down right f2");
    w.typed("1999");
    w.shell.update_in(w.cx, |s, window, cx| assert!(s.may_close_window(window, cx)));
    let kept = fs::read_to_string(w.root.join("Autre.md")).unwrap();
    assert_eq!(kept, "---\nstatut: lu\nstation: nord\nyear: 1999\n---\n# Autre\n");
}

#[gpui::test]
fn a_cell_that_cannot_be_written_says_so_and_changes_nothing(cx: &mut TestAppContext) {
    let several = "---\nyear: 3\nnotes: |\n  une\n  deux\n---\n";
    let mut w = open(cx, "base-refused", "# Fiche\n");
    fs::write(w.root.join("Bloc.md"), several).unwrap();
    let list = list(&mut w, "B.base", BASE);
    let said = |w: &mut Window| {
        w.shell.read_with(w.cx, |s, _| s.toasts.iter().map(|t| t.text.to_string()).collect::<Vec<_>>())
    };
    w.keys("home down down right right f2");
    assert!(said(&mut w).iter().any(|text| text.contains("plusieurs lignes")), "{:?}", said(&mut w));
    // Another program breaks the front matter while the cell is typed in.
    w.keys("left f2");
    w.typed("4");
    let broken = "---\nyear: [3\n---\n";
    fs::write(w.root.join("Bloc.md"), broken).unwrap();
    w.keys("enter");
    assert_eq!(fs::read_to_string(w.root.join("Bloc.md")).unwrap(), broken);
    assert!(said(&mut w).iter().any(|text| text.contains("Non réécrite « Bloc »")), "{:?}", said(&mut w));
    assert!(drawn(&mut w, &list).iter().all(|row| !row.contains("|4|")), "the cell shows what the note holds");
}

/// Where the others are checked, a note without the property has a box to check too. A column that nothing says the kind
/// of, or that holds something else as well, is typed in.
#[gpui::test]
fn an_empty_cell_among_boxes_is_checked(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-boxes", "---\nlu: false\nmixte: true\n---\n# Fiche\n");
    fs::write(w.root.join("Autre.md"), "---\nmixte: oui\n---\n# Autre\n").unwrap();
    let base = "views:\n  - name: Tout\n    order: [file.name, lu, vide, mixte]\n";
    let list = list(&mut w, "B.base", base);
    assert_eq!(drawn(&mut w, &list), ["Andy Clark|||", "Autre|||oui", "Fiche|false||true"]);
    let typing = |w: &mut Window| list.read_with(w.cx, |list, _| list.is_typing());
    w.click("base-cell-0-1");
    assert!(!typing(&mut w), "it is not a text");
    assert_eq!(drawn(&mut w, &list)[0], "Andy Clark|true||");
    let clark = w.root.join("Andy Clark.md");
    assert_eq!(fs::read_to_string(&clark).unwrap(), "---\nlu: true\n---\n# Andy Clark\n");
    // Again, as any box; and with the keys.
    w.click("base-cell-0-1");
    assert_eq!(fs::read_to_string(&clark).unwrap(), "---\nlu: false\n---\n# Andy Clark\n");
    w.keys("down f2");
    assert!(!typing(&mut w));
    assert_eq!(drawn(&mut w, &list)[1], "Autre|true||oui");
    // Nothing says what these hold.
    for cell in ["base-cell-0-2", "base-cell-0-3"] {
        w.click(cell);
        assert!(typing(&mut w), "{cell}");
        w.keys("escape");
    }
    // The note nobody touched keeps every byte.
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "---\nlu: false\nmixte: true\n---\n# Fiche\n");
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
    assert_eq!(drawn(&mut w, &shown), ["Fiche"]);
    assert!(w.cx.debug_bounds("base-problem").is_none() && w.cx.debug_bounds("base-notice").is_none());
    // Nothing kept: said, and no key is a trap.
    w.typed("introuvable");
    assert!(w.cx.debug_bounds("base-empty").is_some());
    w.keys("enter down up end home f2 enter space shift-down secondary-a escape");
    assert_eq!(drawn(&mut w, &shown), ["Fiche"]);
}

#[gpui::test]
fn a_new_base_lists_the_folder_and_follows_its_name(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-new", "# Fiche\n");
    fs::create_dir(w.root.join("Lectures")).unwrap();
    fs::write(w.root.join("Lectures/Un.md"), "---\nstatut: lu\n---\n").unwrap();
    w.shell.update(w.cx, |s, cx| s.rescan(cx));
    w.settle();
    let inside = w.root.join("Lectures/Un.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&inside, window, cx));
    w.settle();
    w.cx.dispatch_action(NewBase);
    w.settle();
    let made = w.root.join("Lectures/Lectures.base");
    let text = fs::read_to_string(&made).unwrap();
    assert!(text.contains("file.inFolder") && text.contains("note.statut"), "{text}");
    let list = w.shell.read_with(w.cx, |s, _| s.pane().list_view().cloned().expect("it opens"));
    let rows = drawn(&mut w, &list);
    assert!(rows.len() == 1 && rows[0].starts_with("Un|") && rows[0].contains("lu"), "{rows:?}");
    // A second one takes a free name.
    w.cx.dispatch_action(NewBase);
    w.settle();
    assert!(w.root.join("Lectures/Lectures 2.base").exists());
    assert_eq!(fs::read_to_string(&made).unwrap(), text);
}

/// A window of 420 points, the least the app is drawn for.
#[gpui::test]
fn nothing_of_the_view_lies_over_the_rest_in_a_narrow_window(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-narrow", "# Fiche\n");
    let base = "views:\n  - {name: Tout, order: [file.name]}\n  - {name: À lire plus tard, order: [file.name]}\n";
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
    let mut w = open(cx, "base-links", "# Fiche\n");
    fs::create_dir(w.root.join("Loin")).unwrap();
    fs::write(w.root.join("Loin/Autre.md"), "# Autre\n").unwrap();
    list(&mut w, "B.base", "views: [{order: [file.name, file.folder]}]\n");
    w.keys("secondary-a");
    w.keys("secondary-c");
    let copied = w.cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    let mut links: Vec<&str> = copied.lines().collect();
    links.sort();
    assert_eq!(links, ["[[Andy Clark]]", "[[Autre]]", "[[Fiche]]", "[[Loin/Autre|Autre]]"]);
}

#[gpui::test]
fn a_selected_note_that_goes_leaves_the_count_of_the_bar(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-gone", "# Fiche\n");
    let list = list(&mut w, "B.base", BASE);
    w.keys("secondary-a");
    assert_eq!(list.read_with(w.cx, |list, _| list.selected_count()), 3);
    fs::remove_file(w.root.join("Autre.md")).unwrap();
    watch(w.cx);
    w.settle();
    assert_eq!(list.read_with(w.cx, |list, _| list.selected_count()), 2);
}

/// The wheel turned down reads further; it does not push the columns out of view.
#[gpui::test]
fn a_vertical_wheel_leaves_the_columns_where_they_are(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "base-wheel");
    for i in 0..60 {
        fs::write(root.join(format!("N{i}.md")), "---\na: 1\n---\n").unwrap();
    }
    let columns = "a, b, c, d, e, f, g, h, i, j, k, l";
    let base = root.join("B.base");
    fs::write(&base, format!("views:\n  - type: table\n    name: Tout\n    order: [file.name, {columns}]\n")).unwrap();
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
