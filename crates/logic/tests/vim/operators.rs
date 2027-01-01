use super::editor::{I, N, Row, check};

pub const ROWS: &[Row] = &[
    ("|on four", "dw", "|four", N),
    ("|on four three", "2dw", "|three", N),
    ("|on four three twelve", "d3w", "|twelve", N),
    ("|a b c d e f g", "2d3w", "|g", N),
    ("on |four\nthree", "dw", "on| \nthree", N),
    ("|four\nthree", "dw", "|\nthree", N),
    ("on |four", "dw", "on| ", N),
    ("|on four", "de", "| four", N),
    ("on fou|r", "db", "on |r", N),
    ("on f|our", "d0", "|our", N),
    ("  on f|our", "d^", "  |our", N),
    ("on| four", "d$", "o|n", N),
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
    ("|on four", "cw", "| four", I),
    ("|on four", "cwx<Esc>", "|x four", N),
    ("on |a b", "cwx<Esc>", "on |x b", N),
    ("on|  four", "cwx<Esc>", "on|xfour", N),
    ("|on four three", "c2wx<Esc>", "|x three", N),
    ("on |four", "cbx<Esc>", "|xfour", N),
    ("  o|n\nb", "ccx<Esc>", "|x\nb", N),
    ("|a\nb\nc", "2ccx<Esc>", "|x\nc", N),
    ("|a\nb\nc", "cjx<Esc>", "|x\nc", N),
    ("|on four", "ywP", "on| on four", N),
    ("on fou|r", "yb", "on |four", N),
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
    ("|👍éclair", "2x", "|clair", N),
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

pub const EDGES: &[Row] = &[
    ("|on \n  four", "dw", "|\n  four", N),
    ("|on\n\n\nfour", "d3w", "|four", N),
    ("x |on\nfour three", "d2w", "x |three", N),
    ("|f(\na\n)", "d%", "|", N),
    ("  |f(\na\n)  \nb", "d%", "|b", N),
    ("|\non", "cwx<Esc>", "|x\non", N),
    ("|\non", "dw", "|on", N),
    ("|ab", "dhx", "|b", N),
    ("|ab", "chx<Esc>", "|xab", N),
    ("on |four\n\n", "d}", "on| \n\n", N),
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
