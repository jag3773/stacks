//! A board rewritten by another program while something is typed in it: the field stays, on its own card or column.

use super::properties::{Window, open};
use super::*;
use crate::views::kanban::Slot;

const BOARD: &str = "---\nkanban: true\n---\n# Projet\n\n## Un\n\n- [ ] a\n- [ ] b\n\n## Deux\n\n- [ ] c\n";

/// The board, with a field open on `slot` and `keys` typed in it.
fn typing<'a>(cx: &'a mut TestAppContext, name: &str, slot: Slot, keys: &str) -> Window<'a> {
    let mut w = open(cx, name, BOARD);
    w.shell.update_in(w.cx, |s, window, cx| s.board_write(slot, window, cx));
    w.settle();
    w.typed(keys);
    w
}

/// Another program makes `text` of the note, and the app hears of it.
fn outside(w: &mut Window, text: &str) {
    fs::write(&w.note, text).unwrap();
    w.shell.update(w.cx, |s, cx| s.reread_panes(cx));
    w.settle();
    assert_eq!(w.text(), text, "the text of the other program, and nothing half typed");
    assert_eq!(fs::read_to_string(&w.note).unwrap(), text);
}

/// Nothing was kept beside the note: the two versions did not clash.
fn no_copy(w: &Window) {
    let names: Vec<_> = fs::read_dir(&*w.root).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(names.iter().filter(|name| name.to_string_lossy().starts_with("Fiche")).count(), 1, "{names:?}");
}

fn slot(w: &mut Window) -> Option<Slot> {
    w.shell.read_with(w.cx, |s, _| s.pane().board.field().as_ref().map(|(slot, _)| *slot))
}

#[gpui::test]
fn a_card_being_rewritten_is_followed(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-card", Slot::Card(0, 1), "ie");
    w.keys("left");
    // A card right above, and a column before.
    let theirs = BOARD.replace("## Un\n", "## Zéro\n\n## Un\n").replace("- [ ] b\n", "- [ ] neuve\n- [ ] b\n");
    outside(&mut w, &theirs);
    assert_eq!(slot(&mut w), Some(Slot::Card(1, 2)));
    // The keys are still there, and the cursor where it was.
    w.typed("l");
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] b\n", "- [ ] bile\n"));
    no_copy(&w);
}

/// Moved to another column, and checked there.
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
    let mut w = typing(cx, "out-new", Slot::New(0), "Appeler Pa");
    let theirs = BOARD.replace("- [ ] b\n", "- [ ] b\n- [ ] d'eux\n");
    outside(&mut w, &theirs);
    w.typed("ul");
    w.keys("enter");
    assert_eq!(w.text(), theirs.replace("- [ ] d'eux\n", "- [ ] d'eux\n- [ ] Appeler Paul\n"));
    no_copy(&w);
}

/// The card is gone, or says something else: what is typed is a new card of its column, and no other is written over.
#[gpui::test]
fn what_is_typed_in_a_card_that_went_is_a_new_card(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-gone", Slot::Card(0, 0), "h");
    let theirs = BOARD.replace("- [ ] a\n", "").replace("## Un\n", "## Zéro\n\n## Un\n");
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

/// Two cards say the same: the one that is left is not the one that was being rewritten.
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
    let mut w = typing(cx, "out-column", Slot::Column(1), " bis");
    let theirs = BOARD.replace("## Un\n", "## Zéro\n\n## Un\n");
    outside(&mut w, &theirs);
    assert_eq!(slot(&mut w), Some(Slot::Column(2)));
    // Then it goes: no other column takes the name.
    let gone = theirs.replace("\n## Deux\n\n- [ ] c\n", "");
    outside(&mut w, &gone);
    w.keys("enter");
    assert_eq!(w.text(), format!("{gone}\n## Deux bis\n"));
}

/// The board has no column left: what is typed is not lost for it.
#[gpui::test]
fn a_board_emptied_meanwhile_keeps_what_is_typed(cx: &mut TestAppContext) {
    let mut w = typing(cx, "out-empty", Slot::New(1), "tapée");
    let theirs = "---\nkanban: true\n---\n# Projet\n";
    outside(&mut w, theirs);
    w.keys("enter");
    assert!(w.text().contains("tapée"), "{}", w.text());
}

/// A gesture waits to be saved when the field opens: the save merges what the other program wrote.
#[gpui::test]
fn the_merge_of_a_save_does_not_move_the_field_to_another_card(cx: &mut TestAppContext) {
    let mut w = open(cx, "out-merge", BOARD);
    w.shell.update_in(w.cx, |s, window, cx| {
        s.board_edit(|text| crate::views::kanban::tick(text, (1, 0)), cx);
        s.board_write(Slot::Card(0, 1), window, cx);
    });
    w.settle();
    w.typed("ien");
    fs::write(&w.note, BOARD.replace("- [ ] a\n", "- [ ] neuve\n- [ ] a\n")).unwrap();
    w.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
    w.settle();
    let merged = BOARD.replace("- [ ] a\n", "- [ ] neuve\n- [ ] a\n").replace("- [ ] c\n", "- [x] c\n");
    assert_eq!(w.text(), merged);
    w.keys("enter");
    assert_eq!(w.text(), merged.replace("- [ ] b\n", "- [ ] bien\n"));
}

/// The first of two that say the same goes: the other, with its own details, is not the one that was being written.
#[gpui::test]
fn the_twin_that_is_left_is_never_written_over(cx: &mut TestAppContext) {
    let board = |columns: &str| format!("---\nkanban: true\n---\n# Projet\n\n{columns}");
    let cards = ("## Un\n\n- [ ] a\n    - détail 1\n", "- [ ] a\n    - détail 2\n- [ ] b\n");
    let titles = ("## A\n\n- [ ] x\n\n", "## A\n\n- [ ] y\n");
    for (name, slot, before, after, added) in [
        (
            "out-twin-card",
            Slot::Card(0, 0),
            cards.0.to_string() + cards.1,
            format!("## Un\n\n{}", cards.1),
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
