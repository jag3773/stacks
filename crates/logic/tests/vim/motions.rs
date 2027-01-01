use super::editor::{N, Row, V, check};

pub const ROWS: &[Row] = &[
    ("ab|c", "h", "a|bc", N),
    ("ab|c", "9h", "|abc", N),
    ("a\n|b", "h", "a\n|b", N),
    ("a|bc", "l", "ab|c", N),
    ("a|bc", "9l", "ab|c", N),
    ("ab|c\nd", "l", "ab|c\nd", N),
    ("|we have", "w", "we |have", N),
    ("|we, have", "w", "we|, have", N),
    ("|we, have three", "3w", "we, have |three", N),
    ("we |have", "w", "we hav|e", N),
    ("we ha|ve", "b", "we |have", N),
    ("we |have", "b", "|we have", N),
    ("we, have |three", "2b", "we|, have three", N),
    ("|we have", "e", "w|e have", N),
    ("w|e have", "e", "we hav|e", N),
    ("|we have three", "2e", "we hav|e three", N),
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
    ("|olé déjà", "w", "olé |déjà", N),
    ("olé déj|à", "b", "olé |déjà", N),
    ("|olé déjà", "e", "ol|é déjà", N),
    ("|olé déjà", "fj", "olé dé|jà", N),
    ("|olé déjà", "fà", "olé déj|à", N),
    ("|漢字かな カナ", "w", "漢字|かな カナ", N),
    ("|a👍b", "l", "a|👍b", N),
    ("a👍|b", "h", "a|👍b", N),
    ("|we 👍👍 have", "2w", "we 👍👍 |have", N),
];

pub const ACROSS_LINES: &[Row] = &[
    ("a|b\ncd", "j", "ab\nc|d", N),
    ("ab\nc|d", "k", "a|b\ncd", N),
    ("|a\nb\nc\nd", "2j", "a\nb\n|c\nd", N),
    ("a|b", "j", "a|b", N),
    ("a|b", "k", "a|b", N),
    ("abc|d\na\nefgh", "jj", "abcd\na\nefg|h", N),
    ("abc|d\n\nefgh", "jj", "abcd\n\nefg|h", N),
    ("|ab\na\nefgh", "$jj", "ab\na\nefg|h", N),
    ("abc|d\na\nefgh", "jhj", "abcd\na\nefg|h", N),
    ("éé|é\nabc", "j", "ééé\nab|c", N),
    ("w|e\nhave", "w", "we\n|have", N),
    ("we\n|have", "b", "|we\nhave", N),
    ("w|e\nhave", "e", "we\nhav|e", N),
    ("|we\n\nhave", "w", "we\n|\nhave", N),
    ("we\n\n|have", "b", "we\n|\nhave", N),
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

#[test]
fn a_character_is_a_whole_grapheme_and_a_column() {
    check(&[
        ("|👨‍👩‍👧b", "l", "👨‍👩‍👧|b", N),
        ("👨‍👩‍👧|b", "h", "|👨‍👩‍👧b", N),
        ("|👨‍👩‍👧b", "x", "|b", N),
        ("a|e\u{301}b", "x", "a|b", N),
        ("|abe\u{301}", "fé", "ab|e\u{301}", N),
        ("漢字|か\nabcd", "j", "漢字か\nab|cd", N),
        ("|👨‍👩‍👧🇫🇷x", "vl", "👨‍👩‍👧|🇫🇷x", V),
        ("|👨‍👩‍👧🇫🇷x", "3r-", "--|-", N),
    ]);
}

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
