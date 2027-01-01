use super::editor::{I, N, Row, check};

pub const ROWS: &[Row] = &[
    ("we ha|ve three", "diw", "we | three", N),
    ("we| have", "diw", "we|have", N),
    ("we ha|ve three", "daw", "we |three", N),
    ("we ha|ve", "daw", "w|e", N),
    ("|we have three", "2daw", "|three", N),
    ("|we have three", "3diw", "| three", N),
    ("  w|e", "daw", " | ", N),
    ("we |a b", "ciwx<Esc>", "we |x b", N),
    ("we |a", "ciw", "we |", I),
    ("we h|ave", "yiwP", "we hav|ehave", N),
    ("we d|éjà vu", "ciwx<Esc>", "we |x vu", N),
    ("x \"a |b\" y", "di\"", "x \"|\" y", N),
    ("x \"a |b\" y", "da\"", "x |y", N),
    ("|x \"a b\"", "ci\"z<Esc>", "x \"|z\"", N),
    ("x \"a\"| \"b\"", "di\"", "x \"a\"|\"b\"", N),
    ("x |\"a\" \"b\"", "di\"", "x \"|\" \"b\"", N),
    ("\"a\\\"|b\"", "di\"", "\"|\"", N),
    ("x \"|a", "di\"", "x \"|a", N),
    ("x 'a |b' y", "di'", "x '|' y", N),
    ("x 'a |b' y", "da'", "x |y", N),
    ("olé's '|a'", "ci'x<Esc>", "olé's '|x'", N),
    ("f(a, |b)", "di(", "f(|)", N),
    ("f(a, |b)", "da(", "|f", N),
    ("f|(a)", "di(", "f(|)", N),
    ("f(a|)", "di(", "f(|)", N),
    ("f(a, (|b))", "2di(", "f(|)", N),
    ("f(a, (|b))", "da(", "f(a, |)", N),
    ("|f(a)", "ci(x<Esc>", "f(|x)", N),
    ("f(|)", "ci(x<Esc>", "f(|x)", N),
    ("[[pa|ge]]", "di[", "[[|]]", N),
    ("[[pa|ge]]", "2di[", "[|]", N),
    ("[[pa|ge]]", "da[", "[|]", N),
    ("{a |b} c", "di{", "{|} c", N),
    ("{a |b} c", "da{", "| c", N),
    ("{\n  a|b\n}", "di{", "{\n|}", N),
    ("{\n  a|b\n  c\n}", "ci{x<Esc>", "{\n|x\n}", N),
    ("(a\n|b)", "da(", "|", N),
];

pub const PARAGRAPHS: &[Row] = &[
    ("a\nb|c\n\nd", "dip", "|\nd", N),
    ("a\n|bc\n\nd", "dap", "|d", N),
    ("a\n\n|b\n\nc", "dip", "a\n\n|\nc", N),
    ("a\n\nb\n|c", "dap", "|a", N),
    ("a\n|\n\nb", "dip", "a\n|b", N),
    ("a\n|\n\nb\nc\n\nd", "dap", "a\n|\nd", N),
    ("|a\n\nb\n\nc", "2dap", "|c", N),
    ("|a\nb\n\nc", "cipx<Esc>", "|x\n\nc", N),
    ("|a\nb\n\nc", ">ip", "    |a\n    b\n\nc", N),
    ("a\n|b\n\nc", "yipP", "|a\nb\na\nb\n\nc", N),
];

#[test]
fn words_quotes_and_brackets() {
    check(ROWS);
}

#[test]
fn paragraphs() {
    check(PARAGRAPHS);
}
