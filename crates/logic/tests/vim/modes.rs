//! `i a I A o O v V Esc`, undo and redo.

use logic::vim::{EditOp, Key, KeyCode, Mode, StrText};

use super::editor::{Editor, I, L, N, Row, V, check};

pub const ROWS: &[Row] = &[
    ("a|bc", "i", "a|bc", I),
    ("a|bc", "ix<Esc>", "a|xbc", N),
    ("a|bc", "ax<Esc>", "ab|xc", N),
    ("ab|c", "ax<Esc>", "abc|x", N),
    ("|", "ax<Esc>", "|x", N),
    ("  ab|c", "Ix<Esc>", "  |xabc", N),
    ("|  ", "Ix<Esc>", "  |x", N),
    ("a|bc\nd", "A", "abc|\nd", I),
    ("a|bc\nd", "Ax<Esc>", "abc|x\nd", N),
    ("a|b\nc", "ox<Esc>", "ab\n|x\nc", N),
    ("a|b", "ox<Esc>", "ab\n|x", N),
    ("a|b\nc", "Ox<Esc>", "|x\nab\nc", N),
    ("a\nb|c", "Ox<Esc>", "a\n|x\nbc", N),
    ("|abc", "i<Esc>", "|abc", N),
    ("ab|c", "i<Esc>", "a|bc", N),
    // Counts repeat what is typed.
    ("|a", "3ixy<Esc>", "xyxyx|ya", N),
    ("|a", "2Ax<Esc>", "ax|x", N),
    ("|a\nb", "2ox<Esc>", "a\nx\n|x\nb", N),
    ("a\n|b", "2Oxy<Esc>", "a\nxy\nx|y\nb", N),
    ("a|bcd", "v", "a|bcd", V),
    ("a|bcd", "V", "a|bcd", L),
    ("a|bcd", "vl<Esc>", "ab|cd", N),
    ("a|bcd", "vv", "a|bcd", N),
    ("a|bcd", "vV", "a|bcd", L),
    ("a|bcd", "Vv", "a|bcd", V),
    // Escape drops an unfinished command.
    ("a|bcd", "2d<Esc>x", "a|cd", N),
];

#[test]
fn modes() {
    check(ROWS);
}

#[test]
fn undo_and_redo_go_one_command_at_a_time() {
    let mut e = Editor::new("|un deux trois");
    e.press("dwdw").press("u");
    assert_eq!(e.text, "deux trois");
    e.press("u");
    assert_eq!(e.text, "un deux trois");
    e.press("<C-r>");
    assert_eq!(e.text, "deux trois");
    e.press("<C-r>").press("2u");
    assert_eq!(e.text, "un deux trois");
}

#[test]
fn all_that_one_key_does_is_one_undo_step() {
    let mut e = Editor::new("|un\ndeux\ntrois");
    e.press("3J").press("u");
    assert_eq!(e.text, "un\ndeux\ntrois");
    e.press("cwx<Esc>j.").press("u");
    assert_eq!(e.text, "x\ndeux\ntrois");
}

#[test]
fn insert_mode_leaves_the_typing_to_the_editor() {
    let mut e = Editor::new("|");
    assert_eq!(e.key(&Key::char('i')), [EditOp::MoveCursor(0), EditOp::SetMode(Mode::Insert)]);
    for key in [Key::char('é'), Key::named(KeyCode::Enter), Key::named(KeyCode::Backspace), Key::ctrl('k')] {
        assert_eq!(e.key(&key), [EditOp::Pass(key)]);
    }
    assert_eq!(e.text, "é");
}

#[test]
fn keys_that_are_not_vims_go_to_the_editor() {
    let save = Key { cmd: true, ..Key::char('s') };
    let mut e = Editor::new("|ab");
    assert_eq!(e.key(&save), [EditOp::Pass(save)]);
    e.press("v");
    assert_eq!(e.key(&save), [EditOp::Pass(save)]);
    e.press("<Esc>");
    assert_eq!(e.key(&Key::named(KeyCode::Right)), [EditOp::Pass(Key::named(KeyCode::Right))]);
    // In the text they would type: normal mode keeps them.
    assert_eq!(e.key(&Key::named(KeyCode::Enter)), []);
    assert_eq!(e.key(&Key::char('Z')), []);
}

#[test]
fn a_command_being_typed_can_be_shown() {
    let mut e = Editor::new("|un deux");
    e.press("\"+2d3");
    assert_eq!(e.state.pending(), "\"+2d3");
    e.press("w");
    assert_eq!(e.state.pending(), "");
    e.press(":wq");
    assert_eq!(e.state.prompt().as_deref(), Some(":wq"));
}

#[test]
fn reset_forgets_the_mode_but_not_the_register() {
    let mut e = Editor::new("|un deux");
    e.press("yw").press("v2");
    e.state.reset();
    assert_eq!((e.state.mode(), e.state.pending(), e.state.head()), (Mode::Normal, "", None));
    (e.text, e.cursor, e.mode) = ("autre".into(), 0, Mode::Normal);
    e.press("P");
    assert_eq!(e.text, "un autre");
}

#[test]
fn a_cursor_put_past_the_end_of_its_line_acts_on_the_last_character() {
    let mut state = logic::vim::VimState::new();
    let ops = logic::vim::feed(&mut state, &Key::char('x'), &StrText { text: "abc", cursor: 3 });
    assert_eq!(ops, [EditOp::Replace { range: 2..3, with: String::new() }, EditOp::MoveCursor(1)]);
}
