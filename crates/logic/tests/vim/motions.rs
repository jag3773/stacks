//! `h j k l w b e 0 ^ $ gg G f F t T ; , % { }` and their counts.

use super::editor::{N, Row, V, check};

pub const ROWS: &[Row] = &[
    ("ab|c", "h", "a|bc", N),
    ("ab|c", "9h", "|abc", N),
    ("a\n|b", "h", "a\n|b", N),
    ("a|bc", "l", "ab|c", N),
    ("a|bc", "9l", "ab|c", N),
    ("ab|c\nd", "l", "ab|c\nd", N),
    ("|un deux", "w", "un |deux", N),
    ("|un, deux", "w", "un|, deux", N),
    ("|un, deux trois", "3w", "un, deux |trois", N),
    ("un |deux", "w", "un deu|x", N),
    ("un de|ux", "b", "un |deux", N),
    ("un |deux", "b", "|un deux", N),
    ("un, deux |trois", "2b", "un|, deux trois", N),
    ("|un deux", "e", "u|n deux", N),
    ("u|n deux", "e", "un deu|x", N),
    ("|un deux trois", "2e", "un deu|x trois", N),
    ("  ab|c", "0", "|  abc", N),
    ("  ab|c", "^", "  |abc", N),
    ("a|   ", "^", "|a   ", N),
    ("  a|bc", "$", "  ab|c", N),
    ("a|bcabc", "fc", "ab|cabc", N),
    ("a|bcabc", "2fc", "abcab|c", N),
    ("a|bcabc", "3fc", "a|bcabc", N),
    ("abcab|c", "Fa", "abc|abc", N),
    ("abcab|c", "2Fa", "|abcabc", N),
    ("|abcabc", "tc", "a|bcabc", N),
    ("|abcabc", "2tc", "abca|bc", N),
    ("abcab|c", "Ta", "abca|bc", N),
    ("|a.b.c.d", "f.;", "a.b|.c.d", N),
    ("|a.b.c.d", "f.2;", "a.b.c|.d", N),
    ("|a.b.c.d", "f.;,", "a|.b.c.d", N),
    ("|a.b.c.d", "t.;", "a.|b.c.d", N),
    ("a.b.c.|d", "T.;", "a.b.|c.d", N),
    ("|f(a, (b))", "%", "f(a, (b)|)", N),
    ("f(a, (b)|)", "%", "f|(a, (b))", N),
    ("|{ [ ] }", "%", "{ [ ] |}", N),
    ("x |[", "%", "x |[", N),
    // Outside of ASCII.
    ("|été déjà", "w", "été |déjà", N),
    ("été déj|à", "b", "été |déjà", N),
    ("|été déjà", "e", "ét|é déjà", N),
    ("|été déjà", "fj", "été dé|jà", N),
    ("|été déjà", "fà", "été déj|à", N),
    ("|漢字かな カナ", "w", "漢字|かな カナ", N),
    ("|a👍b", "l", "a|👍b", N),
    ("a👍|b", "h", "a|👍b", N),
    ("|un 👍👍 deux", "2w", "un 👍👍 |deux", N),
];

pub const ACROSS_LINES: &[Row] = &[
    ("a|b\ncd", "j", "ab\nc|d", N),
    ("ab\nc|d", "k", "a|b\ncd", N),
    ("|a\nb\nc\nd", "2j", "a\nb\n|c\nd", N),
    ("a|b", "j", "a|b", N),
    ("a|b", "k", "a|b", N),
    // The column is remembered over a short line; $ keeps to the ends.
    ("abc|d\na\nefgh", "jj", "abcd\na\nefg|h", N),
    ("abc|d\n\nefgh", "jj", "abcd\n\nefg|h", N),
    ("|ab\na\nefgh", "$jj", "ab\na\nefg|h", N),
    ("abc|d\na\nefgh", "jhj", "abcd\na\nefg|h", N),
    ("éé|é\nabc", "j", "ééé\nab|c", N),
    ("u|n\ndeux", "w", "un\n|deux", N),
    ("un\n|deux", "b", "|un\ndeux", N),
    ("u|n\ndeux", "e", "un\ndeu|x", N),
    // An empty line is a word.
    ("|un\n\ndeux", "w", "un\n|\ndeux", N),
    ("un\n\n|deux", "b", "un\n|\ndeux", N),
    ("|ab\ncd", "2$", "ab\nc|d", N),
    ("a\nb\n  c|d", "gg", "|a\nb\n  cd", N),
    ("|a\nb\n  cd", "G", "a\nb\n  |cd", N),
    ("|a\n  b\nc", "2G", "a\n  |b\nc", N),
    ("a\n  b\n|c", "2gg", "a\n  |b\nc", N),
    ("|a\nb", "99G", "a\n|b", N),
    ("|a\nb\nc\nd", "50%", "a\n|b\nc\nd", N),
    ("|f(\n  x\n)", "%", "f(\n  x\n|)", N),
    ("|a\nb\n\nc", "}", "a\nb\n|\nc", N),
    ("|a\n\nb\n\nc", "2}", "a\n\nb\n|\nc", N),
    ("|a\nbc", "}", "a\nb|c", N),
    ("a\n\nb\n|c", "{", "a\n|\nb\nc", N),
    ("a\n\nb\n\n|c", "2{", "a\n|\nb\n\nc", N),
    ("a\n|b", "{", "|a\nb", N),
    ("|a.b\nc.d", "f.j;", "a.b\nc|.d", N),
];

#[test]
fn motions_in_a_line() {
    check(ROWS);
}

#[test]
fn motions_across_lines() {
    check(ACROSS_LINES);
}

/// Here a character is what the reader sees. Vim counts the parts of an emoji, and the columns of the screen.
#[test]
fn a_character_is_a_whole_grapheme_and_a_column() {
    check(&[
        ("|👨‍👩‍👧b", "l", "👨‍👩‍👧|b", N),
        ("👨‍👩‍👧|b", "h", "|👨‍👩‍👧b", N),
        ("|👨‍👩‍👧b", "x", "|b", N),
        ("a|e\u{301}b", "x", "a|b", N),
        // The accent typed as one character finds the one written as two.
        ("|abe\u{301}", "fé", "ab|e\u{301}", N),
        ("漢字|か\nabcd", "j", "漢字か\nab|cd", N),
        ("|👨‍👩‍👧🇫🇷x", "vl", "👨‍👩‍👧|🇫🇷x", V),
        ("|👨‍👩‍👧🇫🇷x", "3r-", "--|-", N),
    ]);
}

/// Notes from Windows keep their line ends: the cursor never lands on one, and a line goes with the whole of it.
#[test]
fn windows_line_ends() {
    check(&[
        ("|ab\r\ncd", "$", "a|b\r\ncd", N),
        ("|ab\r\ncd", "j", "ab\r\n|cd", N),
        ("|ab\r\n\r\ncd", "}", "ab\r\n|\r\ncd", N),
        ("|ab\r\ncd\r\nef", "dd", "|cd\r\nef", N),
        ("ab\r\n|cd", "dd", "|ab", N),
        ("a|b\r\ncd", "J", "ab| cd", N),
        ("a|b\r\ncd", "D", "|a\r\ncd", N),
    ]);
}
