//! The page of a folder over a list or a table: when it goes, what was under it is there again, with the keys.

use super::bases::list;
use super::properties::{Window, open};
use super::*;

const BASE: &str = "views:\n  - name: Tout\n    order: [file.name]\n";

/// The page of the vault's folder, over what the pane shows; its filter has the keys.
fn cover(w: &mut Window) {
    let folder = w.root.to_path_buf();
    w.shell.update_in(w.cx, |s, window, cx| s.open_listing(folder, window, cx));
    w.settle();
    assert!(w.shell.read_with(w.cx, |s, _| s.pane().listing().is_some()));
}

/// The list is shown, has its ticked row and the keys.
fn list_is_back(w: &mut Window) {
    w.settle();
    w.shell.update_in(w.cx, |s, window, cx| {
        assert!(s.pane().listing().is_none(), "the page is gone");
        let list = s.pane().list_view().expect("the list, not the note under it").read(cx);
        assert_eq!(list.selected_count(), 1);
        assert!(list.has_keys(window, cx));
    });
}

#[gpui::test]
fn a_list_is_back_when_its_page_goes(cx: &mut TestAppContext) {
    let mut w = open(cx, "over-list", "# Fiche\n");
    list(&mut w, "B.base", BASE);
    w.keys("space");
    cover(&mut w);
    // A PDF opens in its own application: the page goes, and nothing takes its place.
    let pdf = w.root.join("rapport.pdf");
    fs::write(&pdf, "").unwrap();
    w.shell.update(w.cx, |s, cx| s.open_note(&pdf, cx));
    list_is_back(&mut w);
}

#[gpui::test]
fn back_from_a_page_returns_to_its_list(cx: &mut TestAppContext) {
    let mut w = open(cx, "over-back", "# Fiche\n");
    list(&mut w, "B.base", BASE);
    w.keys("space");
    cover(&mut w);
    w.shell.update_in(w.cx, |s, window, cx| s.travel(false, window, cx));
    list_is_back(&mut w);
}

#[gpui::test]
fn a_table_is_back_when_its_page_goes(cx: &mut TestAppContext) {
    let mut w = open(cx, "over-table", "# Fiche\n");
    let table = w.root.join("Table.csv");
    fs::write(&table, "a,b\n1,2\n").unwrap();
    w.shell.update_in(w.cx, |s, window, cx| s.open(&table, window, cx));
    w.settle();
    cover(&mut w);
    w.shell.update(w.cx, |s, cx| {
        s.pane_mut().drop_pages();
        cx.notify();
    });
    w.settle();
    w.shell.update_in(w.cx, |s, window, cx| {
        let sheet = s.pane().sheet().expect("the table, not the note under it");
        assert!(sheet.focus_handle(cx).is_focused(window));
    });
}
