use logic::vim::{EditOp, Key};

use super::editor::{Editor, N, Row, V, check, keys};

pub const ROWS: &[Row] = &[
    ("|a b a b", "/b<CR>", "a |b a b", N),
    ("|a b a b", "2/b<CR>", "a b a |b", N),
    ("a b a |b", "/b<CR>", "a |b a b", N),
    ("a b |a b", "?b<CR>", "a |b a b", N),
    ("|a b a b", "?b<CR>", "a b a |b", N),
    ("|a b a b", "/b<CR>n", "a b a |b", N),
    ("|a b a b", "/b<CR>N", "a b a |b", N),
    ("|a b\na b\nb", "/b<CR>2n", "a b\na b\n|b", N),
    ("a b\na |b\nb", "?b<CR>n", "a b\na b\n|b", N),
    ("a b\na |b\nb", "?b<CR>N", "a b\na |b\nb", N),
    ("|a b", "/z<CR>", "|a b", N),
    ("|a b", "/z<Esc>x", "| b", N),
    ("|a xb c", "/b<BS>x<CR>", "a |xb c", N),
    ("|on four", "/<BS>x", "|n four", N),
    ("|on one on", "*", "on one |on", N),
    ("|on one on", "**", "|on one on", N),
    ("|. on .on on", "*", ". on .|on on", N),
    ("|café cafés\ncafé", "*", "café cafés\n|café", N),
    ("|on four three", "d/th<CR>", "|three", N),
    ("|on four on", "/on<CR>ggdn", "|on", N),
    ("|on four three", "v/r<CR>", "on fou|r three", V),
];

#[test]
fn searching() {
    check(ROWS);
}

#[test]
fn an_empty_search_takes_the_last_pattern() {
    let mut e = Editor::new("|a b a b");
    e.press("/b<CR>/<CR>");
    assert_eq!(e.marked(), "a b a |b");
}

#[test]
fn a_search_tells_the_editor_what_to_light_up() {
    let mut e = Editor::new("|on four on");
    e.press("/on<CR>").press("N*");
    assert_eq!(e.asked, ["/on", "?on", r"/\<on\>"]);
    assert_eq!(e.press("/zz").key(&keys("<CR>")[0]), [EditOp::Search { pattern: "zz".into(), forward: true }]);
}

#[test]
fn ex_commands_go_to_the_editor() {
    let mut e = Editor::new("|a");
    e.press(":w<CR>:q<CR>:wq<CR>:noh<CR>:nohlsearch<CR>:<CR>:zz<CR>");
    assert_eq!(e.asked, [":w", ":q", ":wq", ":noh", ":noh", ":zz"]);
    e.press(":w<Esc>x");
    assert_eq!((e.asked.len(), e.text.as_str()), (6, ""));
    assert_eq!(e.key(&Key::char('n')), []);
}
