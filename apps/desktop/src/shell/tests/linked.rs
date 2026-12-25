//! The links of the open note, in the right dock.

use super::*;

fn bounds(cx: &mut gpui::VisualTestContext, name: &str) -> Option<Bounds<Pixels>> {
    settle(cx);
    cx.debug_bounds(leak(name.to_string()))
}

/// The names of the rows, those the note links to after a `|`.
fn rows(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> String {
    settle(cx);
    shell.read_with(cx, |s, _| {
        let names: Vec<_> = s.nav.rows_of(Mode::Links).iter().map(|row| row.name.clone()).collect();
        let (from, to) = names.split_at(names.len() - s.backlinks.out.len());
        format!("{} | {}", from.join(", "), to.join(", "))
    })
}

#[gpui::test]
fn the_links_of_a_note_show_beside_it(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "linked");
    fs::create_dir(root.join("People")).unwrap();
    let write = |name: &str, text: &str| fs::write(root.join(name), text).unwrap();
    write(
        "Mind.md",
        "---\nauthors: \"[[Clark]]\"\n---\n# Mind\n\n[[Tools]], [[tools|again]], [[Mind#Part]], [[Ideas/Otto]]\n",
    );
    write("Tools.md", "# Tools\n\nThe case is where the *argument* turns, see [[Mind|the paper]].\n");
    write("Plan.md", "# Plan\n\n- [[Mind]]\n");
    write("People/Clark.md", "# Clark\n");
    cx.simulate_resize(size(px(1360.), px(860.)));
    shell.update(cx, |s, _| s.nav.restore(""));
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Mind.md"), window, cx));

    // On a first launch the pane is there, at the right of the note.
    assert_eq!(rows(&shell, cx), "Plan, Tools | Clark, Tools, Otto");
    let (dock, note) = (bounds(cx, "dock-right").unwrap(), bounds(cx, "pane-0").unwrap());
    assert!(dock.left() >= note.right() && note.size.width >= px(440.), "{dock:?} {note:?}");
    let said = shell.read_with(cx, |s, _| (s.links_title(), s.backlinks.rows[1].1.clone()));
    assert_eq!(said, ("Liée depuis 2 notes".into(), "The case is where the argument turns, see the paper.".into()));
    let (from, heading, to) =
        (bounds(cx, "nav-row-Tools").unwrap(), bounds(cx, "links-to").unwrap(), bounds(cx, "link-to-Clark").unwrap());
    assert!(from.bottom() <= heading.top() && heading.bottom() <= to.top());

    // The keys go through both lists, a note that is in each included; what is not written yet waits for Enter.
    cx.simulate_keystrokes("secondary-l");
    let at = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| s.selected_row());
    for ix in 0..5 {
        cx.simulate_keystrokes("down");
        settle(cx);
        assert_eq!(at(cx), Some(ix));
    }
    assert!(!root.join("Ideas/Otto.md").exists());
    let shown = shell.read_with(cx, |s, _| s.pane().path.clone());
    assert_eq!(shown, Some(root.join("Tools.md")), "the preview stays on the row before");

    // A click on a link opens it, and the pane becomes its own.
    let clark = bounds(cx, "link-to-Clark").unwrap().center();
    cx.simulate_click(clark, gpui::Modifiers::none());
    assert_eq!(rows(&shell, cx), "Mind | ");
    assert!(shell.read_with(cx, |s, _| s.pane().path == Some(root.join("People/Clark.md"))));

    // A narrow window keeps its room for the note.
    cx.simulate_resize(size(px(860.), px(720.)));
    assert!(bounds(cx, "dock-right").is_none());
}
