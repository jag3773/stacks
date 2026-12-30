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

/// Beside a note, down to the least window: the views of the library go as many to a line as there is room for, the
/// buttons over them take few lines, and nothing lies over something else.
#[gpui::test]
fn the_top_of_the_list_takes_few_lines_in_a_narrow_pane(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "narrow-views");
    write(&root, "References/un.md", "---\ncitekey: un\ntitle: Un\n---\n");
    watch(cx);
    cx.simulate_resize(size(px(1400.), px(800.)));
    shell.update_in(cx, |s, window, cx| s.create_library_list(window, cx));
    until("the list", cx, |cx| shell.read_with(cx, |s, _| s.pane().list_view().is_some()));
    let list = shell.read_with(cx, |s, _| s.active);
    shell.update_in(cx, |s, window, cx| s.open_aside(&root.join("References/un.md"), window, cx));
    shell.update_in(cx, |s, window, cx| s.focus_pane(list, window, cx));
    let mut widths = Vec::new();
    for wide in [360., 420., 500., 640., 760., 900., 1100., 1400.] {
        cx.simulate_resize(size(px(wide), px(800.)));
        settle(cx);
        let page = cx.debug_bounds("base").unwrap_or_else(|| panic!("{wide}: the list is not drawn"));
        widths.push(page.size.width);
        let lines = |ids: &[&'static str], cx: &mut Cx| {
            let all: Vec<_> = ids.iter().map(|id| inside(id, page, cx)).collect();
            for (at, one) in all.iter().enumerate() {
                assert!(all[at + 1..].iter().all(|other| !one.intersects(other)), "{wide}: {all:?}");
            }
            // Those of one line have their middles at one height.
            let mut lines: Vec<_> = all.iter().map(|of| of.center().y.round()).collect();
            lines.sort();
            lines.dedup();
            (lines.len(), all)
        };
        let (over, top) = lines(&["base-title", "base-filter", "library-import", "library-add"], cx);
        let views: [&'static str; 8] = std::array::from_fn(|n| leak(format!("base-view-{n}")));
        let (under, views) = lines(&views, cx);
        assert!(top.iter().all(|one| one.bottom() <= views[0].top()), "{wide}: {top:?} over {views:?}");
        // A view goes to the next line only when the whole width has no room for it.
        for pair in views.windows(2).filter(|pair| pair[1].top() > pair[0].top()) {
            let ends = pair[0].right() + px(6.) + pair[1].size.width;
            assert!(ends > page.right() - px(20.), "{wide}: {pair:?} in {page:?}");
        }
        if page.size.width >= px(240.) {
            assert!(over <= 3 && under <= 4, "{wide}: {over} and {under} lines in {page:?}");
        }
    }
    assert!(widths.iter().any(|w| *w < px(320.)) && widths.iter().any(|w| *w > px(500.)), "{widths:?}");
}

/// The title of a list is whole as soon as the page has room for it alone: the filter goes under it when it must. One
/// longer than the page is cut, inside it.
#[gpui::test]
fn the_title_of_a_list_is_whole_where_it_fits(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "narrow-title");
    for (name, long) in
        [("Lectures de tout cet été", false), ("Lectures à reprendre avant la fin de tout cet été", true)]
    {
        let file = root.join(format!("{name}.base"));
        fs::write(&file, "views: [{order: [file.name]}]\n").unwrap();
        watch(cx);
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&file, window, cx));
        until("the list", cx, |cx| shell.read_with(cx, |s, _| s.pane().list_view().is_some()));
        let theme = shell.read_with(cx, |s, _| s.theme);
        let needs = cx.update(|window, _| {
            let font = gpui::Font { weight: gpui::FontWeight::BOLD, ..gpui::font(crate::ui::assets::TITLE) };
            let run = gpui::TextRun { len: name.len(), font, ..Default::default() };
            window.text_system().shape_line(name.into(), theme.px(24.), &[run], None).width
        });
        let (mut under, mut beside, mut cut) = (0, 0, 0);
        for wide in (360..1500).step_by(20) {
            cx.simulate_resize(size(px(wide as f32), px(800.)));
            settle(cx);
            let page = cx.debug_bounds("base").unwrap();
            let title = inside("base-title", page, cx);
            let filter = inside("base-filter", page, cx);
            assert!(!title.intersects(&filter), "{wide}: {title:?} and {filter:?}");
            let room = page.size.width - theme.px(40.);
            if room >= needs + px(1.) {
                assert!(title.size.width >= needs - px(1.), "{wide}: {title:?} for {needs:?} in {page:?}");
            } else {
                cut += 1;
            }
            let below = filter.top() >= title.bottom();
            assert_eq!(below, room < needs + theme.px(108.), "{wide}: {title:?}, {filter:?}, {needs:?} in {page:?}");
            if below { under += 1 } else { beside += 1 }
        }
        assert!(under > 0 && beside > 0 && (cut > 0 || !long), "{name}: {under}, {beside}, {cut}");
    }
}
