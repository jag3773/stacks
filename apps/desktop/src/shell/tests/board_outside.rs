use super::properties::{Window, open};
use super::*;
use crate::views::kanban::Slot;

const BOARD: &str = "---\nkanban: true\n---\n# Project\n\n## One\n\n- [ ] a\n- [ ] b\n\n## Two\n\n- [ ] c\n";

fn typing<'a>(cx: &'a mut TestAppContext, name: &str, slot: Slot, keys: &str) -> Window<'a> {
    let mut w = open(cx, name, BOARD);
    w.shell.update_in(w.cx, |s, window, cx| s.board_write(slot, window, cx));
    w.settle();
    w.typed(keys);
    w
}

fn outside(w: &mut Window, text: &str) {
    fs::write(&w.note, text).unwrap();
    w.shell.update(w.cx, |s, cx| s.reread_panes(cx));
    w.settle();
    assert_eq!(w.text(), text, "the text of the other program, and nothing half typed");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), text);
}

fn no_copy(w: &Window) {
    let names: Vec<_> = fs::read_dir(&*w.root).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(names.iter().filter(|name| name.to_string_lossy().starts_with("Folio")).count(), 1, "{names:?}");
}

fn slot(w: &mut Window) -> Option<Slot> {
    w.shell.read_with(w.cx, |s, _| s.pane().board.field().as_ref().map(|(slot, _)| *slot))
}

#[gpui::test]
fn a_card_being_rewritten_is_followed(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-card", Slot::Card(0, 1), "ie");
    w.keys("left");
    let theirs = BOARD.replace("## One\n", "## Zoë\n\n## One\n").replace("- [ ] b\n", "- [ ] fresh\n- [ ] b\n");
    outside(&mut w, &theirs);
    assert_eq!(slot(&mut w), Some(Slot::Card(1, 2)));
    w.typed("l");
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] b\n", "- [ ] bile\n"));
    no_copy(&w);
}

#[gpui::test]
fn a_card_carried_elsewhere_is_found(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-moved", Slot::Card(0, 0), "h");
    let theirs = BOARD.replace("- [ ] a\n", "").replace("- [ ] c\n", "- [ ] c\n- [x] a\n");
    outside(&mut w, &theirs);
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [x] a\n", "- [x] ah\n"));
}

#[gpui::test]
fn a_card_added_there_meanwhile_does_not_clash(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-new", Slot::New(0), "Call Pa");
    let theirs = BOARD.replace("- [ ] b\n", "- [ ] b\n- [ ] theirs\n");
    outside(&mut w, &theirs);
    w.typed("ul");
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] theirs\n", "- [ ] theirs\n- [ ] Call Paul\n"));
    no_copy(&w);
}

#[gpui::test]
fn what_is_typed_in_a_card_that_went_is_a_new_card(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-gone", Slot::Card(0, 0), "h");
    let theirs = BOARD.replace("- [ ] a\n", "").replace("## One\n", "## Zoë\n\n## One\n");
    outside(&mut w, &theirs);
    w.typed("a");
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] b\n", "- [ ] b\n- [ ] aha\n"));
}

#[gpui::test]
fn a_card_that_went_before_anything_is_typed_stays_gone(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-untyped", Slot::Card(0, 0), "");
    let theirs = BOARD.replace("- [ ] a\n", "");
    outside(&mut w, &theirs);
    assert_eq!(slot(&mut w), None);
    w.keys("enter");
    assert_eq!(w.text(), theirs);
}

#[gpui::test]
fn the_twin_of_a_card_that_went_is_left_alone(cx: &mut TestAppContext) {
    let mut w = open(cx, "out-twin", &BOARD.replace("- [ ] c\n", "- [ ] a\n"));
    w.shell.update_in(w.cx, |s, window, cx| s.board_write(Slot::Card(0, 0), window, cx));
    w.settle();
    w.typed("h");
    let theirs = BOARD.replace("- [ ] a\n", "").replace("- [ ] c\n", "- [ ] a\n");
    outside(&mut w, &theirs);
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] b\n", "- [ ] b\n- [ ] ah\n"));
}

#[gpui::test]
fn a_column_being_renamed_is_followed_or_added(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-column", Slot::Column(1), " more");
    let theirs = BOARD.replace("## One\n", "## Zoë\n\n## One\n");
    outside(&mut w, &theirs);
    assert_eq!(slot(&mut w), Some(Slot::Column(2)));
    let gone = theirs.replace("\n## Two\n\n- [ ] c\n", "");
    outside(&mut w, &gone);
    w.keys("enter");
    assert_eq!(w.text(), format!("{gone}\n## Two more\n"));
}

#[gpui::test]
fn a_board_emptied_meanwhile_keeps_what_is_typed(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-empty", Slot::New(1), "café");
    let theirs = "---\nkanban: true\n---\n# Project\n";
    outside(&mut w, theirs);
    w.keys("enter");
    assert!(w.text().contains("café"), "{}", w.text());
}

#[gpui::test]
fn the_merge_of_a_save_does_not_move_the_field_to_another_card(cx: &mut TestAppContext) {
    let mut w = open(cx, "out-merge", BOARD);
    w.shell.update_in(w.cx, |s, window, cx| {
        s.board_edit(|text| crate::views::kanban::tick(text, (1, 0)), cx);
        s.board_write(Slot::Card(0, 1), window, cx);
    });
    w.settle();
    w.typed("ike");
    fs::write(&w.note, BOARD.replace("- [ ] a\n", "- [ ] fresh\n- [ ] a\n")).unwrap();
    w.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    w.settle();
    let merged = BOARD.replace("- [ ] a\n", "- [ ] fresh\n- [ ] a\n").replace("- [ ] c\n", "- [x] c\n");
    assert_eq!(w.text(), merged);
    w.keys("enter");
    assert_eq!(w.text(), merged.replace("- [ ] b\n", "- [ ] bike\n"));
}

#[gpui::test]
fn the_twin_that_is_left_is_never_written_over(cx: &mut TestAppContext) {
    let board = |columns: &str| format!("---\nkanban: true\n---\n# Project\n\n{columns}");
    let cards = ("## One\n\n- [ ] a\n    - detail 1\n", "- [ ] a\n    - detail 2\n- [ ] b\n");
    let titles = ("## A\n\n- [ ] x\n\n", "## A\n\n- [ ] y\n");
    for (name, slot, before, after, added) in [
        (
            "out-twin-card",
            Slot::Card(0, 0),
            cards.0.to_string() + cards.1,
            format!("## One\n\n{}", cards.1),
            "- [ ] ah\n",
        ),
        ("out-twin-title", Slot::Column(0), titles.0.to_string() + titles.1, titles.1.to_string(), "\n## Ah\n"),
    ] {
        let mut w = open(cx, name, &board(&before));
        w.shell.update_in(w.cx, |s, window, cx| s.board_write(slot, window, cx));
        w.settle();
        w.typed("h");
        outside(&mut w, &board(&after));
        w.keys("enter");
        assert_eq!(w.text(), board(&after) + added);
    }
}
