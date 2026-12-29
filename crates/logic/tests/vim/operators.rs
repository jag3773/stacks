//! `d c y > <` with motions, `dd cc yy`, and `x D C r J ~`.

use super::editor::{I, N, Row, check};

pub const ROWS: &[Row] = &[
    ("|un deux", "dw", "|deux", N),
    ("|un deux trois", "2dw", "|trois", N),
    ("|un deux trois quatre", "d3w", "|quatre", N),
    ("|a b c d e f g", "2d3w", "|g", N),
    // The last word of a line leaves the line break.
    ("un |deux\ntrois", "dw", "un| \ntrois", N),
    ("|deux\ntrois", "dw", "|\ntrois", N),
    ("un |deux", "dw", "un| ", N),
    ("|un deux", "de", "| deux", N),
    ("un deu|x", "db", "un |x", N),
    ("un d|eux", "d0", "|eux", N),
    ("  un d|eux", "d^", "  |eux", N),
    ("un| deux", "d$", "u|n", N),
    ("a|bcabc", "dfc", "a|abc", N),
    ("a|bcabc", "d2fc", "|a", N),
    ("a|bcabc", "2dfc", "|a", N),
    ("a|bcabc", "dtc", "a|cabc", N),
    ("abcab|c", "dFa", "abc|c", N),
    ("f|(a)b", "d%", "f|b", N),
    ("a|bc", "dh", "|bc", N),
    ("a|bc", "dl", "a|c", N),
    ("a\n|b\nc\nd", "dj", "a\n|d", N),
    ("a\nb\n|c\nd", "dk", "a\n|d", N),
    ("a\n|b\nc\nd", "dG", "|a", N),
    ("a\nb\n|c\nd", "dgg", "|d", N),
    ("a|b\nc\n\nd", "d}", "|a\n\nd", N),
    ("|ab\nc\n\nd", "d}", "|\nd", N),
    ("a|b", "dj", "a|b", N),
    ("|a\nb\nc", "dd", "|b\nc", N),
    ("a\n  b\n|c", "dd", "a\n  |b", N),
    ("|a\n  b", "dd", "  |b", N),
    ("|a", "dd", "|", N),
    ("a\n|b\nc\nd", "2dd", "a\n|d", N),
    ("a\n|b\nc", "3dd", "|a", N),
    ("|un deux", "cw", "| deux", I),
    ("|un deux", "cwx<Esc>", "|x deux", N),
    ("un |a b", "cwx<Esc>", "un |x b", N),
    ("un|  deux", "cwx<Esc>", "un|xdeux", N),
    ("|un deux trois", "c2wx<Esc>", "|x trois", N),
    ("un |deux", "cbx<Esc>", "|xdeux", N),
    ("  u|n\nb", "ccx<Esc>", "|x\nb", N),
    ("|a\nb\nc", "2ccx<Esc>", "|x\nc", N),
    ("|a\nb\nc", "cjx<Esc>", "|x\nc", N),
    ("|un deux", "ywP", "un| un deux", N),
    ("un deu|x", "yb", "un |deux", N),
    ("a|b\nc", "yy", "a|b\nc", N),
    ("a|b\ncd", "yj", "a|b\ncd", N),
    ("ab\nc|d", "yk", "a|b\ncd", N),
    ("|a\nb\nc", ">>", "    |a\nb\nc", N),
    ("|a\nb\nc", "2>>", "    |a\n    b\nc", N),
    ("|a\n\nc", ">G", "    |a\n\n    c", N),
    ("        a|b", "<<", "    |ab", N),
    ("  a|b", "<<", "|ab", N),
    ("    a\n    |b", "<k", "|a\nb", N),
    ("a\n|b\n\nc", ">}", "a\n    |b\n\nc", N),
];

pub const SINGLE_KEYS: &[Row] = &[
    ("a|bcd", "x", "a|cd", N),
    ("a|bcd", "2x", "a|d", N),
    ("a|bcd", "9x", "|a", N),
    ("ab|c", "x", "a|b", N),
    ("|\na", "x", "|\na", N),
    ("|👍été", "2x", "|té", N),
    ("a|bc\nd", "D", "|a\nd", N),
    ("a|b\ncd\ne", "2D", "|a\ne", N),
    ("a|bc\nd", "C", "a|\nd", I),
    ("a|bc\nd", "Cx<Esc>", "a|x\nd", N),
    ("|\nd", "Cx<Esc>", "|x\nd", N),
    ("a|bcd", "rx", "a|xcd", N),
    ("a|bcd", "2ré", "aé|éd", N),
    ("a|bcd", "4rx", "a|bcd", N),
    ("a|bcd", "r<CR>", "a\n|cd", N),
    ("a|bcd", "r<Esc>x", "a|cd", N),
    ("a|b\n  cd", "J", "ab| cd", N),
    ("|a\nb\nc\nd", "3J", "a b| c\nd", N),
    ("|a \nb", "J", "a |b", N),
    ("|a\n) b", "J", "a|) b", N),
    ("|a\n\nb", "J", "|a\nb", N),
    ("|\nb", "J", "|b", N),
    ("|b", "J", "|b", N),
    ("|aBc", "~", "A|Bc", N),
    ("|aBcd", "3~", "AbC|d", N),
    ("|é1ab", "9~", "É1A|B", N),
];

/// Where Vim's rules for the ends of lines show.
pub const EDGES: &[Row] = &[
    ("|un \n  deux", "dw", "|\n  deux", N),
    ("|un\n\n\ndeux", "d3w", "|deux", N),
    ("x |un\ndeux trois", "d2w", "x |trois", N),
    ("|f(\na\n)", "d%", "|", N),
    ("  |f(\na\n)  \nb", "d%", "|b", N),
    ("|\nun", "cwx<Esc>", "|x\nun", N),
    ("|\nun", "dw", "|un", N),
    ("|ab", "dhx", "|b", N),
    ("|ab", "chx<Esc>", "|xab", N),
    ("un |deux\n\n", "d}", "un| \n\n", N),
];

#[test]
fn operators_with_motions() {
    check(ROWS);
}

#[test]
fn commands_of_one_key() {
    check(SINGLE_KEYS);
}

#[test]
fn ends_of_lines() {
    check(EDGES);
}

#[test]
fn a_letter_with_no_single_capital_stays() {
    check(&[("|ßa", "2~", "ß|A", N)]);
}

#[test]
fn a_huge_count_neither_hangs_nor_fills_the_memory() {
    check(&[("a|b\nc", "99999999999999999999x", "|a\nc", N), ("a|b\nc", "99999999dd", "|", N)]);
    let mut e = super::editor::Editor::new("|abc");
    e.press("yy99999999p").press("u99999999ix<Esc>");
    assert!(e.text.len() < 10_000_000);
}
