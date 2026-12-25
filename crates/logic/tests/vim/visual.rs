//! What keys do over a selection.

use logic::vim::{EditOp, Key};

use super::editor::{Editor, I, L, N, Row, V, check};

pub const ROWS: &[Row] = &[
    ("a|bcd", "vld", "a|d", N),
    ("abc|d", "vhhd", "|a", N),
    ("a|bcd", "vlx", "a|d", N),
    ("a|bcd", "vlcx<Esc>", "a|xd", N),
    ("a|bcd", "vlc", "a|d", I),
    ("ab|cd", "vhy", "a|bcd", N),
    ("a|b\ncd", "v$d", "a|cd", N),
    ("a|b\ncd", "vjd", "|a", N),
    ("un |deux trois", "ved", "un | trois", N),
    ("|a\nb\nc", "vj>", "    |a\n    b\nc", N),
    ("|a\nb", "vj2>", "        |a\n        b", N),
    ("|    a\n    b", "Vj<", "|a\nb", N),
    ("a\nb|c\nd", "Vd", "a\n|d", N),
    ("a|b\nc\nd", "Vjcx<Esc>", "|x\nd", N),
    ("a|b\nc", "Vyjp", "ab\nc\n|ab", N),
    ("ab\nc|d", "Vky", "a|b\ncd", N),
    ("a|b\ncd", "Vjy", "|ab\ncd", N),
    ("a|bc\nd", "vD", "|d", N),
    ("a|bc\nd", "vCx<Esc>", "|x\nd", N),
    ("a|bcd", "vlrx", "a|xxd", N),
    ("a|b\ncd", "vjrx", "a|x\nxx", N),
    ("a|bCd", "vl~", "a|Bcd", N),
    ("|ab\ncd", "V~", "|AB\ncd", N),
    ("|a\nb\nc", "VjJ", "a| b\nc", N),
    ("|a\nb\nc", "vJ", "a| b\nc", N),
    ("|ab cd", "ylwvep", "ab |a", N),
    ("|ab cd", "yiwwviwpviwp", "ab c|d", N),
    ("|ab cd", "yiwwviwPviwP", "ab a|b", N),
    ("|ab\ncd", "yyjVp", "ab\n|ab", N),
    ("|ab\ncde", "yyjlvp", "ab\nc\n|ab\ne", N),
    ("|ab\ncd", "yljVp", "ab\n|a", N),
    ("|a.b.c", "vf.;d", "|c", N),
    ("|abc", "v9l", "abc|", V),
    ("|a\nb\nc", "vG", "a\nb\n|c", V),
];

pub const OBJECTS: &[Row] = &[
    ("un de|ux trois", "viwd", "un | trois", N),
    ("un d|eux trois", "viwiwd", "un |trois", N),
    ("un d|eux trois quatre", "vawawd", "un |quatre", N),
    ("f(a, (|b))", "vi(d", "f(a, (|))", N),
    ("f(a, (|bc))", "vi(i(d", "f(|)", N),
    ("f(a, (|b))", "va(a(d", "|f", N),
    ("\"a |b\"", "vi\"d", "\"|\"", N),
    ("{\n  a|b\n}", "vi{d", "{\n|}", N),
    ("a\n|b\n\nc", "vip", "a\n|b\n\nc", L),
    ("|a\nb\n\nc", "vipd", "|\nc", N),
    ("|a\nb\n\nc\n\nd", "vipipd", "|c\n\nd", N),
    ("|a\n\nb\n\nc", "Vapapd", "|", N),
];

#[test]
fn selections() {
    check(ROWS);
}

#[test]
fn objects_select_and_grow() {
    check(OBJECTS);
}

#[test]
fn the_selection_to_paint_holds_the_character_under_the_cursor() {
    let mut e = Editor::new("a|éc\nde");
    e.press("v");
    assert_eq!((e.selection.clone(), e.state.head()), (Some(1..3), Some(1)));
    e.press("l");
    assert_eq!((e.selection.clone(), e.state.head()), (Some(1..4), Some(3)));
    // Past the last character, the line break is in.
    e.press("$");
    assert_eq!((e.selection.clone(), e.state.head()), (Some(1..5), Some(4)));
    e.press("V");
    assert_eq!(e.selection, Some(0..4));
    e.press("<Esc>");
    assert_eq!((e.selection, e.cursor), (None, 3));
}

#[test]
fn a_command_over_a_selection_says_where_the_mode_goes() {
    let mut e = Editor::new("a|bcd");
    e.press("vl");
    let ops = e.key(&Key::char('d'));
    let gone = EditOp::Replace { range: 1..3, with: String::new() };
    assert_eq!(ops, [gone, EditOp::MoveCursor(1), EditOp::SetMode(logic::vim::Mode::Normal)]);
}
