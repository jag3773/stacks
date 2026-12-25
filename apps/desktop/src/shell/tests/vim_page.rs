//! Vim mode and the page as it is drawn: displayed lines, tables, the card of the properties.

use super::properties::{NOTE, Window};
use super::vim::{place, selected, vim};
use super::*;
use crate::views::editor::Shown as Front;

#[gpui::test]
fn the_card_is_out_of_reach(cx: &mut TestAppContext) {
    let mut w = vim(cx, "vim-card", NOTE);
    let title = NOTE.find("# Titre").unwrap();
    place(&mut w, NOTE.find("Texte").unwrap());
    w.typed("gg");
    assert_eq!((w.caret(), w.front()), (title, Front::Card));
    w.typed("/year");
    w.keys("enter");
    assert_eq!(w.caret(), title, "what the card hides is not found");
    w.typed("dG");
    assert_eq!((w.text().as_str(), w.front()), (&NOTE[..title], Front::Card));
    w.typed("u");
    assert_eq!(w.text(), NOTE);
    // Up from under the card goes in it, whose cells are not in Vim mode; Escape leaves it.
    w.typed("ggj");
    w.keys("up");
    assert!(w.cell().is_some());
    w.keys("enter");
    w.typed("x");
    w.keys("enter escape");
    assert!(w.cell().is_none());
    assert!(w.text().contains('x') && w.text().ends_with("# Titre\n\nTexte\n"));
    assert_eq!(w.saved(), w.text());
}

#[gpui::test]
fn gj_and_gk_follow_the_page(cx: &mut TestAppContext) {
    let long = "mot ".repeat(200);
    let mut w = vim(cx, "vim-gj", &format!("{long}\ncourt\n{long}\n"));
    let place_of = |w: &mut Window| {
        let at = w.caret();
        w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).glyph_at(at)).unwrap()
    };
    w.typed("5l");
    let first = place_of(&mut w);
    w.typed("gj");
    let second = place_of(&mut w);
    assert!(w.caret() < long.len(), "still in the first line of the file: {}", w.caret());
    assert!(second.y > first.y && (second.x - first.x).abs() < px(12.), "{first:?} {second:?}");
    // From the first character of a wrapped line: the same line back, not the one before.
    w.typed("gk");
    assert_eq!(place_of(&mut w), first);
    w.typed("0gjgj");
    let third = place_of(&mut w);
    assert_eq!(
        third.x,
        {
            w.typed("gk");
            place_of(&mut w).x
        },
        "the start of a line stays the start"
    );
    w.typed("gk");
    assert_eq!(w.caret(), 0);
    // Every displayed line is met once, down then up, through the short line.
    let mut down = vec![w.caret()];
    loop {
        w.typed("gj");
        if down.last() == Some(&w.caret()) {
            break;
        }
        down.push(w.caret());
    }
    assert!(down.is_sorted() && down.len() > 8, "{down:?}");
    assert_eq!(*down.last().unwrap(), w.text().len(), "down to the empty last line");
    let mut up = vec![w.caret()];
    for _ in 1..down.len() {
        w.typed("gk");
        up.push(w.caret());
    }
    up.reverse();
    assert_eq!(up, down);
    // With a count, over a selection, and as an operator takes whole lines.
    w.typed("3gj");
    assert_eq!(w.caret(), down[3]);
    w.typed("ggvgj");
    assert_eq!(w.caret().max(selected(&mut w).len()), down[1] + 1);
    w.keys("escape");
    w.typed("ggdgj");
    assert_eq!(w.text(), format!("{long}\n"));
}

#[gpui::test]
fn the_cursor_stays_in_the_cells_of_a_table(cx: &mut TestAppContext) {
    let table = "avant\n\n| a   | b   |\n| --- | --- |\n| un  | deux |\n";
    let mut w = vim(cx, "vim-table", table);
    w.typed("jj");
    assert_eq!(&w.text()[w.caret()..w.caret() + 1], "a");
    w.typed("j");
    assert_eq!(&w.text()[w.caret()..w.caret() + 2], "un", "over the dashes, which are not shown");
    w.typed("k");
    assert_eq!(&w.text()[w.caret()..w.caret() + 1], "a");
    w.typed("jcwquatre");
    w.keys("escape");
    assert!(w.text().contains("| quatre |"), "{}", w.text());
    let typed = w.text();
    w.typed("u");
    assert_eq!(w.text(), table, "the typing and the columns lined up around it are one step");
    w.keys("ctrl-r");
    assert_eq!(w.text(), typed);
}
