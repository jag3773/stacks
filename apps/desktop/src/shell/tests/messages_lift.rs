//! How high the messages stand: above the buttons at the bottom of the pages in sight, and no higher.

use super::bases::list;
use super::properties::{Window, open};
use super::*;

const BASE: &str = "views:\n  - name: Tout\n    order: [file.name]\n";

/// How far the last message is above the bottom of the window.
fn height(w: &mut Window) -> Pixels {
    w.settle();
    let id = w.shell.read_with(w.cx, |s, _| s.toasts.last().unwrap().id);
    let card = w.cx.debug_bounds(leak(format!("toast-card-{id}"))).unwrap();
    w.cx.update(|window, _| window.viewport_size().height) - card.bottom()
}

fn split(w: &mut Window, side: Side) {
    w.shell.update_in(w.cx, |s, window, cx| assert!(s.add_pane(side, window, cx)));
    w.settle();
}

/// A window with a message, the height of that message over a note, and a list with a ticked row.
fn ticked<'a>(cx: &'a mut TestAppContext, name: &str) -> (Window<'a>, Pixels) {
    let mut w = open(cx, name, "# Fiche\n");
    w.cx.simulate_resize(size(px(1000.), px(900.)));
    w.shell.update(w.cx, |s, cx| s.say_with(Tone::Done, "fait", Some(Undo::Import), cx));
    let usual = height(&mut w);
    list(&mut w, "B.base", BASE);
    w.keys("space");
    assert!(w.cx.debug_bounds("base-bar").is_some());
    (w, usual)
}

/// Of two panes one above the other, only the lower one has its bar where the messages are.
#[gpui::test]
fn a_list_in_the_upper_pane_does_not_raise_the_messages(cx: &mut TestAppContext) {
    let (mut w, usual) = ticked(cx, "lift-upper");
    split(&mut w, Side::Down);
    let bar = w.cx.debug_bounds("base-bar").unwrap();
    assert!(bar.bottom() < px(500.), "the list is in the upper pane: {bar:?}");
    assert_eq!(height(&mut w), usual);
    // Alone on the window, its bar is at the bottom.
    w.shell.update_in(w.cx, |s, window, cx| {
        s.focus_side(Side::Up, window, cx);
        s.toggle_zoom(cx);
    });
    let raised = height(&mut w);
    let bar = w.cx.debug_bounds("base-bar").unwrap();
    assert!(raised >= px(900.) - bar.top() && raised < px(980.) - bar.top(), "{raised:?} over {bar:?}");
}

/// The lower pane has the list: the messages stay above its bar, whichever pane has the keys.
#[gpui::test]
fn a_list_in_the_lower_pane_raises_the_messages(cx: &mut TestAppContext) {
    let (mut w, _) = ticked(cx, "lift-lower");
    split(&mut w, Side::Up);
    let raised = height(&mut w);
    let bar = w.cx.debug_bounds("base-bar").unwrap();
    assert!(bar.top() > px(500.), "the list is in the lower pane: {bar:?}");
    assert!(raised >= px(900.) - bar.top() && raised < px(980.) - bar.top(), "{raised:?} over {bar:?}");
}

/// A list that is not in sight has no bar in the way: in a tab behind another, under a page, behind the wide panel.
#[gpui::test]
fn a_list_out_of_sight_does_not_raise_the_messages(cx: &mut TestAppContext) {
    let (mut w, usual) = ticked(cx, "lift-hidden");
    let raised = height(&mut w);
    assert_ne!(raised, usual);
    let panel = w.shell.read_with(w.cx, |s, _| s.nav.panel());
    w.shell.update(w.cx, |s, cx| {
        s.nav.set_panel(Panel::Full);
        cx.notify();
    });
    assert_eq!(height(&mut w), usual, "the panel has the whole window");
    w.shell.update(w.cx, |s, cx| {
        s.nav.set_panel(panel);
        cx.notify();
    });
    assert_eq!(height(&mut w), raised);
    // The page of a folder opens over the list, which keeps its row.
    let folder = w.root.to_path_buf();
    w.shell.update_in(w.cx, |s, window, cx| s.open_listing(folder, window, cx));
    let covered = height(&mut w);
    let kept = w.shell.read_with(w.cx, |s, _| s.pane().listing().is_some() && s.pane().list_view().is_some());
    assert!(kept && w.cx.debug_bounds("base-bar").is_none());
    assert_eq!(covered, usual, "a page is over the list");
    w.shell.update(w.cx, |s, cx| {
        s.pane_mut().drop_pages();
        cx.notify();
    });
    assert_eq!(height(&mut w), raised);
    w.shell.update_in(w.cx, |s, window, cx| s.add_tab(window, cx));
    assert!(w.cx.debug_bounds("base-bar").is_none());
    assert_eq!(height(&mut w), usual, "the list is behind another tab");
}
