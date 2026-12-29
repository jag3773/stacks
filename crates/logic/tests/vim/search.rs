//! `/ ? n N *` and the commands after `:`.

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
    ("|un deux", "/<BS>x", "|n deux", N),
    ("|un une un", "*", "un une |un", N),
    ("|un une un", "**", "|un une un", N),
    ("|. un .un un", "*", ". un .|un un", N),
    ("|été étés\nété", "*", "été étés\n|été", N),
    ("|un deux trois", "d/tr<CR>", "|trois", N),
    ("|un deux un", "/un<CR>ggdn", "|un", N),
    ("|un deux trois", "v/x<CR>", "un deu|x trois", V),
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
    let mut e = Editor::new("|un deux un");
    e.press("/un<CR>").press("N*");
    assert_eq!(e.asked, ["/un", "?un", r"/\<un\>"]);
    // Also when nothing matches, so that the editor can say so.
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
