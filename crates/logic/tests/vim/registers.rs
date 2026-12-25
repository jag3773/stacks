//! `p P`, the unnamed register, the system clipboard, and `.`.

use logic::vim::{EditOp, Key};

use super::editor::{Editor, N, Row, check};

pub const PUT: &[Row] = &[
    ("|ab", "xp", "b|a", N),
    ("|ab cd", "dwP", "ab| cd", N),
    ("|ab cd", "dwp", "cab| d", N),
    ("|ab", "x3p", "baa|a", N),
    ("|a\nb", "yyp", "a\n|a\nb", N),
    ("a\n|  b", "yyp", "a\n  b\n  |b", N),
    ("a\n|b", "yyP", "a\n|b\nb", N),
    ("|a\nb", "yy2p", "a\n|a\na\nb", N),
    ("|a\nb\nc", "ddp", "b\n|a\nc", N),
    ("a\n|b", "ddp", "a\n|b", N),
    ("|a", "ddp", "\n|a", N),
    ("|un\ndeux", "y2wjp", "un\nd|un\ndeuxeux", N),
    ("|ab\ncd", "vjyP", "|ab\ncab\ncd", N),
    ("|", "p", "|", N),
    ("|\na", "jylkp", "|a\na", N),
];

pub const REPEAT: &[Row] = &[
    ("|un deux trois", "cwx<Esc>w.", "x |x trois", N),
    ("|un deux trois", "dw.", "|trois", N),
    ("|a b c d e f", "2dw.", "|e f", N),
    ("|a b c d e f", "dw3.", "|e f", N),
    ("|abc", "x.", "|c", N),
    ("|a\nb\nc", "dd.", "|c", N),
    ("|a", "ix<Esc>.", "|xxa", N),
    ("|a\nb", "Ax<Esc>j.", "ax\nb|x", N),
    ("|a", "ox<Esc>.", "a\nx\n|x", N),
    ("|a", "Ox<Esc>.", "|x\nx\na", N),
    ("|a", "2ix<Esc>.", "xx|xxa", N),
    ("|a", "ix<Esc>3.", "xx|xxa", N),
    ("|a(b) c(d)", "ci(x<Esc>fc.", "a(x) c(|x)", N),
    ("|abcd", "rxl.", "x|xcd", N),
    ("|a\nb\nc", "J.", "a b| c", N),
    ("|abcd", "~.", "AB|cd", N),
    ("|a", "ylp.", "aa|a", N),
    ("|a\nb", ">>j.", "    a\n    |b", N),
    ("|a.b.c", "df..", "|c", N),
    ("|abcdef", "vlx.", "|ef", N),
    ("|a\nb\nc\nd", "Vjd.", "|", N),
    ("|ab ab ab", "vlcx<Esc>w.", "x |x ab", N),
    ("|a", "ix<BS>y<Esc>.", "|yya", N),
];

#[test]
fn putting_back() {
    check(PUT);
}

#[test]
fn the_dot_repeats_the_last_change() {
    check(REPEAT);
}

#[test]
fn a_yank_is_not_a_change() {
    check(&[("|un deux", "yw.", "|un deux", N), ("|abc", "xyl.", "|c", N)]);
}

#[test]
fn a_repeated_insertion_is_the_text_typed_since_the_cursor_moved() {
    let mut e = Editor::new("|a");
    e.press("ibc<Left>d<Esc>");
    assert_eq!(e.marked(), "b|dca");
    e.press("$.");
    assert_eq!(e.marked(), "bdc|da");
}

#[test]
fn a_click_elsewhere_is_not_typing() {
    let mut e = Editor::new("|un deux trois");
    e.press("ix");
    e.cursor = 10;
    e.press("<Esc>.");
    assert_eq!(e.text, "xun deux trois");
}

#[test]
fn a_repeat_is_one_replacement() {
    let mut e = Editor::new("|un deux");
    e.press("cwx<Esc>w");
    let ops = e.key(&Key::char('.'));
    assert_eq!(ops, [EditOp::Replace { range: 2..6, with: "x".into() }, EditOp::MoveCursor(2)]);
}

#[test]
fn plain_yanks_leave_the_system_clipboard_alone() {
    let mut e = Editor::new("|un deux");
    e.clipboard = "ailleurs".into();
    e.press("ywdw");
    assert_eq!(e.clipboard, "ailleurs");
    assert!(!e.state.wants_clipboard(&Key::char('p')));
    e.press("P");
    assert_eq!(e.text, "un deux");
}

#[test]
fn plus_and_star_are_the_system_clipboard() {
    let mut e = Editor::new("|un\ndeux");
    e.press("\"+yy");
    assert_eq!(e.clipboard, "un\n");
    e.press("j\"*yiw");
    assert_eq!(e.clipboard, "deux");
    // Also in the unnamed register, as in Vim.
    e.press("P");
    assert_eq!(e.text, "un\ndeuxdeux");
    e.clipboard = "x".into();
    e.press("\"+");
    assert!(e.state.wants_clipboard(&Key::char('p')));
    e.press("P");
    assert_eq!(e.text, "un\ndeuxxdeux");
    e.press("gg\"+dw");
    assert_eq!((e.text.as_str(), e.clipboard.as_str()), ("\ndeuxxdeux", "un"));
    e.press("\"\"p");
    assert_eq!(e.text, "un\ndeuxxdeux");
}

#[test]
fn whole_lines_from_elsewhere_are_put_as_lines() {
    let mut e = Editor::new("a|b");
    e.clipboard = "x\n".into();
    e.press("\"+p");
    assert_eq!(e.marked(), "ab\n|x");
}

#[test]
fn clipboard_unnamed_sends_everything_there() {
    let mut e = Editor::with_vimrc("|un deux", "set clipboard=unnamed");
    e.press("dw");
    assert_eq!(e.clipboard, "un ");
    e.clipboard = "x".into();
    e.press("P.");
    assert_eq!(e.text, "xxdeux");
}

#[test]
fn a_register_outside_the_table_is_refused() {
    let mut e = Editor::new("|un");
    e.press("\"a");
    assert_eq!(e.state.pending(), "");
}

/// A new line ends as the lines around it do, wherever its text comes from.
#[test]
fn a_new_line_takes_the_line_ends_of_the_note() {
    check(&[
        ("|ab\r\ncd", "yyp", "ab\r\n|ab\r\ncd", N),
        ("|ab\r\ncd", "yyP", "|ab\r\nab\r\ncd", N),
        ("ab\r\n|cd", "yyp", "ab\r\ncd\r\n|cd", N),
        ("ab\r\n|cd", "yy2p", "ab\r\ncd\r\n|cd\r\ncd", N),
        ("|ab\r\ncd\r\nef", "yjGp", "ab\r\ncd\r\nef\r\n|ab\r\ncd", N),
        ("|ab\r\ncd\r\n", "yyjVp", "ab\r\n|ab\r\n", N),
        ("|ab\r\ncd\r\n", "yyjvp", "ab\r\n\r\n|ab\r\nd\r\n", N),
        ("a|b\r\ncd", "ox<Esc>", "ab\r\n|x\r\ncd", N),
        ("ab\r\n|cd", "ox<Esc>", "ab\r\ncd\r\n|x", N),
        ("a|b\r\ncd", "Ox<Esc>", "|x\r\nab\r\ncd", N),
        ("a|b\r\ncd", "2ox<Esc>", "ab\r\nx\r\n|x\r\ncd", N),
        ("a|b\r\ncd", "ox<Esc>2.", "ab\r\nx\r\nx\r\n|x\r\ncd", N),
        ("a|xb\r\ncd", "r<CR>", "a\r\n|b\r\ncd", N),
        ("|ab\ncd", "yyp", "ab\n|ab\ncd", N),
    ]);
}
