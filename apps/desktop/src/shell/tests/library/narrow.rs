//! The library in a narrow window with large text: nothing is cut off, and nothing is over something else.

use super::*;

fn narrow(shell: &Entity<Shell>, cx: &mut Cx) {
    cx.simulate_resize(size(px(420.), px(800.)));
    shell.update_in(cx, |s, window, cx| s.resize_text(Some(8.), window, cx));
    settle(cx);
}

fn inside(id: &'static str, of: gpui::Bounds<Pixels>, cx: &mut Cx) -> gpui::Bounds<Pixels> {
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    let within =
        at.left() >= of.left() && at.right() <= of.right() && at.top() >= of.top() && at.bottom() <= of.bottom();
    assert!(within, "{id}: {at:?} in {of:?}");
    at
}

#[gpui::test]
fn the_list_keeps_its_buttons(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "narrow-list");
    write(&root, "References/un.md", "---\ncitekey: un\ntitle: Un\n---\n");
    watch(cx);
    narrow(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.create_library_list(window, cx));
    settle(cx);
    let window = gpui::Bounds { origin: point(px(0.), px(0.)), size: size(px(420.), px(800.)) };
    inside("library-add", window, cx);
    let filter = inside("base-filter", window, cx);
    for view in ["base-view-0", "base-view-1"] {
        let view = inside(view, window, cx);
        assert!(!view.intersects(&filter), "{view:?} under {filter:?}");
    }
}

#[gpui::test]
fn a_dialog_keeps_its_field_and_buttons(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "narrow-dialog");
    narrow(&shell, cx);
    shell.update_in(cx, |s, window, cx| s.insert_citation(window, cx));
    settle(cx);
    let card = cx.debug_bounds("dialog-cite").unwrap();
    for button in ["dialog-cancel", "cite-more", "dialog-confirm"] {
        inside(button, card, cx);
    }
}
