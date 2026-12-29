//! The rows of a list ticked with the mouse: the bar of what is done with them, a range with Shift, all of them.

use super::bases::list;
use super::properties::{Window, open};
use super::*;
use crate::views::base::ListView;

const BASE: &str = "views:\n  - name: Tout\n    order: [file.name, year]\n";

fn click(w: &mut Window, name: String, held: gpui::Modifiers) {
    let at = w.cx.debug_bounds(Box::leak(name.clone().into_boxed_str())).unwrap_or_else(|| panic!("{name}")).center();
    w.cx.simulate_click(at, held);
    w.settle();
}

fn names(w: &mut Window, list: &Entity<ListView>) -> Vec<String> {
    list.read_with(w.cx, |list, _| list.selected().iter().map(|note| note.stem().to_string()).collect())
}

/// Whatever the length of the list, the bar has a place of its own, and the row just ticked is above it.
#[gpui::test]
fn the_bar_of_the_selection_covers_no_row(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-bar-place", "# Fiche\n");
    for i in 0..40 {
        fs::write(w.root.join(format!("N{i:02}.md")), "---\nyear: 1\n---\n").unwrap();
    }
    let few = "filters:\n  and: [year == 1]\nviews:\n  - {name: Tout, order: [file.name], limit: 12}\n";
    for (name, base) in [("Long.base", BASE), ("Court.base", few)] {
        w.cx.simulate_resize(size(px(860.), px(720.)));
        let list = list(&mut w, name, base);
        let count = list.read_with(w.cx, |list, _| list.drawn().len());
        let table = w.cx.debug_bounds("base-table").unwrap();
        // The last row wholly in sight.
        let seen = |w: &mut Window, row: usize| {
            let name: &'static str = Box::leak(format!("base-row-{row}").into_boxed_str());
            w.cx.debug_bounds(name)
        };
        let last = (0..count).take_while(|row| seen(&mut w, *row).is_some_and(|b| b.bottom() <= table.bottom())).last();
        let last = last.unwrap();
        click(&mut w, format!("base-check-{last}"), gpui::Modifiers::none());
        let (table, bar) = (w.cx.debug_bounds("base-table").unwrap(), w.cx.debug_bounds("base-bar").unwrap());
        assert!(!table.intersects(&bar), "{name}: {bar:?} over {table:?}");
        let row = seen(&mut w, last).unwrap();
        assert!(row.top() >= table.top() && row.bottom() <= table.bottom() + px(0.5), "{name}: {row:?} in {table:?}");
        // The next one up is ticked where it is, and the last of all can be reached.
        click(&mut w, format!("base-check-{}", last - 1), gpui::Modifiers::none());
        assert_eq!(names(&mut w, &list).len(), 2, "{name}");
        w.keys("end");
        click(&mut w, format!("base-check-{}", count - 1), gpui::Modifiers::none());
        let ticked = if last + 1 == count { 1 } else { 3 };
        assert_eq!(names(&mut w, &list).len(), ticked, "{name}");
    }
}

/// The name of a note opens it with a click; with Shift it is a row like the others, and with the secondary key too the
/// note opens to the side, as a link of the text does.
#[gpui::test]
fn shift_and_a_click_on_a_name_select_a_range(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-shift", "---\nyear: \"[[Autre]]\"\n---\n# Fiche\n");
    w.cx.simulate_resize(size(px(1360.), px(860.)));
    let list = list(&mut w, "B.base", BASE);
    w.keys("home");
    click(&mut w, "base-cell-2-0".into(), gpui::Modifiers::shift());
    assert!(w.shell.read_with(w.cx, |s, _| s.groups.len() == 1 && s.pane().list_view().is_some()));
    assert_eq!(names(&mut w, &list), ["Andy Clark", "Autre", "Fiche"]);
    // A link in a cell is in the way of the range no more than the name is.
    w.keys("escape home");
    click(&mut w, "base-link-2-1-0".into(), gpui::Modifiers::shift());
    assert_eq!(names(&mut w, &list), ["Andy Clark", "Autre", "Fiche"]);
    w.keys("escape");
    let both = gpui::Modifiers { shift: true, ..secondary_key() };
    click(&mut w, "base-cell-1-0".into(), both);
    let (panes, path) = w.shell.read_with(w.cx, |s, _| (s.groups.len(), s.pane().path.clone()));
    assert_eq!((panes, path), (2, Some(w.root.join("Autre.md"))));
}

/// One note selected, then hidden by the filter, is not "all the rows" of a list that shows another one.
#[gpui::test]
fn select_all_looks_at_the_rows_not_at_their_number(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-all", "# Fiche\n");
    let list = list(&mut w, "B.base", BASE);
    w.keys("home space");
    assert_eq!(names(&mut w, &list), ["Andy Clark"]);
    w.typed("fiche");
    w.keys("enter");
    assert_eq!(list.read_with(w.cx, |list, _| list.drawn().len()), 1);
    click(&mut w, "base-check-all".into(), gpui::Modifiers::none());
    assert_eq!(names(&mut w, &list), ["Andy Clark", "Fiche"]);
    // Again: the row shown is let go of, the one the filter hides is not.
    click(&mut w, "base-check-all".into(), gpui::Modifiers::none());
    assert_eq!(names(&mut w, &list), ["Andy Clark"]);
}

/// The views of the library take two lines at most in the window as it first opens, the panel beside them.
#[gpui::test]
fn the_views_of_a_base_take_little_height(cx: &mut TestAppContext) {
    let mut w = open(cx, "base-views", "# Fiche\n");
    let names = ["Library", "Queued", "Reading", "Reviewing", "Processed", "Shelved", "Unfiled", "Missing file"];
    let views: String = names.map(|name| format!("  - {{name: {name}, order: [file.name]}}\n")).concat();
    list(&mut w, "B.base", &format!("views:\n{views}"));
    for (wide, lines) in [(860., 2), (1360., 1)] {
        w.cx.simulate_resize(size(px(wide), px(720.)));
        w.settle();
        let tops = ["base-view-0", "base-view-3", "base-view-5", "base-view-7"];
        let mut tops: Vec<_> = tops.iter().map(|name| w.cx.debug_bounds(name).unwrap().top()).collect();
        tops.dedup();
        assert!(tops.len() <= lines, "{wide}: {tops:?}");
    }
}
