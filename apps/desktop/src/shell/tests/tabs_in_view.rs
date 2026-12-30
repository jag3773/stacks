//! With more tabs than the row holds, the tab shown is wholly in view, whatever changes its width or the room.

use super::*;

type Cx = gpui::VisualTestContext;

/// Fifteen notes in tabs, the last one, `abc`, shown: more than the row holds.
fn crowded<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TempDir, Entity<Shell>, &'a mut Cx, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    cx.simulate_resize(size(px(1000.), px(700.)));
    fold_panel(&shell, cx);
    let names = (0..14).map(|n| format!("Note numéro {n}")).chain(["abc".to_string()]);
    let notes: Vec<PathBuf> = names.map(|name| root.join(format!("{name}.md"))).collect();
    for note in &notes {
        fs::write(note, "texte\n").unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    for note in &notes {
        shell.update_in(cx, |s, window, cx| s.open(note, window, cx));
        settle(cx);
    }
    (root, shell, cx, config)
}

/// The tab shown, called `name`, is drawn whole in its row, from its first letter to its cross.
fn whole(shell: &Entity<Shell>, name: &str, cx: &mut Cx) {
    // Frames come only when asked for: what is seen here is what stays on screen.
    cx.run_until_parked();
    let (shown, called) = shell.read_with(cx, |s, cx| (s.groups[0].shown, s.tab_name(s.groups[0].shown, cx)));
    assert_eq!(called, name);
    let row = cx.debug_bounds("tabs-row-0").unwrap();
    let tab = cx.debug_bounds(leak(format!("tab-{shown}"))).unwrap();
    assert!(
        tab.left() >= row.left() - px(0.5) && tab.right() <= row.right() + px(0.5),
        "{name}: {tab:?} is cut by the row {row:?}"
    );
}

#[gpui::test]
fn the_tab_shown_stays_whole_when_its_name_changes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = crowded(cx, "tabs-named");
    whole(&shell, "abc", cx);
    // Its note goes to the trash: a new one is in its place.
    shell.update(cx, |s, cx| s.trash(&root, &root.join("abc.md"), cx));
    whole(&shell, "Nouvelle note", cx);
    // The first line of that note is its name, as it is typed.
    shell.update_in(cx, |s, window, cx| s.focus_pane(s.active, window, cx));
    cx.simulate_input("Un titre long écrit ici");
    whole(&shell, "Un titre long écrit ici", cx);
}

#[gpui::test]
fn the_tab_shown_stays_whole_when_its_file_is_renamed(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = crowded(cx, "tabs-renamed");
    let short = root.join("abc.md");
    for name in ["abcd efgh", "Un nom bien plus long que la place"] {
        let long = root.join(format!("{name}.md"));
        for (from, to, name) in [(&short, &long, name), (&long, &short, "abc")] {
            fs::rename(from, to).unwrap();
            shell.update(cx, |s, cx| s.relocate(from, to, false, cx));
            whole(&shell, name, cx);
        }
    }
}

#[gpui::test]
fn the_tab_shown_stays_whole_when_the_row_narrows(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = crowded(cx, "tabs-room");
    for wide in [900., 640., 420., 1000.] {
        cx.simulate_resize(size(px(wide), px(700.)));
        whole(&shell, "abc", cx);
    }
}

/// The row is not drawn while the other pane has the whole window, which narrows meanwhile.
#[gpui::test]
fn the_tab_shown_is_whole_when_its_pane_comes_back(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = crowded(cx, "tabs-zoom");
    cx.simulate_resize(size(px(1600.), px(700.)));
    shell.update_in(cx, |s, window, cx| assert!(s.add_pane(Side::Right, window, cx)));
    settle(cx);
    whole(&shell, "abc", cx);
    shell.update(cx, |s, cx| s.toggle_zoom(cx));
    settle(cx);
    assert!(cx.debug_bounds("tabs-row-0").is_none(), "the other pane is alone");
    cx.simulate_resize(size(px(1000.), px(700.)));
    settle(cx);
    shell.update(cx, |s, cx| s.toggle_zoom(cx));
    whole(&shell, "abc", cx);
}

/// Another tab is looked for with the wheel: nothing brings the row back while the name and the room stay the same.
#[gpui::test]
fn the_wheel_moves_the_row_of_tabs_freely(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = crowded(cx, "tabs-wheel");
    whole(&shell, "abc", cx);
    let offset = |cx: &mut Cx| shell.read_with(cx, |s, _| s.groups[0].scroll.offset().x);
    let end = offset(cx);
    assert!(end < px(-200.), "the tabs do not fit: {end:?}");
    let position = cx.debug_bounds("tabs-row-0").unwrap().center();
    cx.simulate_event(gpui::ScrollEvent {
        position,
        delta: gpui::ScrollDelta::Pixels(point(px(200.), px(0.))),
        ..Default::default()
    });
    let there = offset(cx);
    assert!(there > end, "the wheel moved the row");
    settle(cx);
    assert_eq!(offset(cx), there);
    // Nor does writing in the note.
    cx.simulate_input("encore");
    settle(cx);
    assert_eq!(offset(cx), there);
}
