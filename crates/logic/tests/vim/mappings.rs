//! `.obsidian.vimrc`: what it may hold, and the mappings at work.

use logic::vim::{EditOp, Key, parse_vimrc};

use super::editor::{Editor, keys};

fn mapped(rc: &str, text: &str, pressed: &str) -> String {
    Editor::with_vimrc(text, rc).press(pressed).marked()
}

#[test]
fn every_kind_of_mapping() {
    assert_eq!(mapped("nmap H ^", "  ab|c", "H"), "  |abc");
    assert_eq!(mapped("imap jj <Esc>", "|a", "ixjj"), "|xa");
    assert_eq!(mapped("vmap L $", "|abc d", "vLd"), "|");
    assert_eq!(mapped("nnoremap Y y$", "a|bc", "YP"), "ab|cbc");
    // `noremap` holds in normal and visual mode and after an operator; `nmap` in normal mode only.
    assert_eq!(mapped("noremap H ^", "  ab|c", "dH"), "  |c");
    assert_eq!(mapped("noremap H ^", "  ab|c", "vHd"), " | ");
    assert_eq!(mapped("nmap j k", "a\n|b\nc", "dj"), "|a");
    assert_eq!(mapped("nmap H ^\nunmap H", "  ab|c", "H"), "  ab|c");
    assert_eq!(mapped("nmap x <Nop>", "|abc", "x"), "|abc");
    assert_eq!(mapped("nmap <C-r> dd", "|a\nb", "<C-r>"), "|b");
    assert_eq!(mapped("nmap <Space> x", "|abc", " "), "|bc");
}

#[test]
fn recursive_or_not() {
    let rc = "nmap a b\nnnoremap b x\n";
    assert_eq!(mapped(rc, "|abc", "a"), "|bc");
    let rc = "nnoremap a w\nnnoremap w x\n";
    assert_eq!(mapped(rc, "|abc d", "a"), "abc |d");
    // A mapping that starts with itself does not start again there.
    assert_eq!(mapped("nmap j jx", "|ab\ncd", "j"), "ab\n|d");
}

#[test]
fn a_mapping_that_never_ends_is_left_out() {
    let rc = parse_vimrc("nmap a b\nnmap b a\nnmap Q x");
    assert_eq!((rc.mappings.len(), rc.warnings.len()), (1, 2));
}

#[test]
fn a_mapping_is_one_undo_step() {
    let mut e = Editor::with_vimrc("|un deux", "nmap Q cwfin<Esc>wx\nnmap S ddp");
    e.press("Q");
    assert_eq!(e.marked(), "fin |eux");
    e.press("u");
    assert_eq!(e.text, "un deux");
    let mut e = Editor::with_vimrc("|a\nb", "nmap S ddp");
    assert_eq!(e.press("S").marked(), "b\n|a");
    assert_eq!(e.press("u").text, "a\nb");
    assert_eq!(e.press("S.").marked(), "b\na\n|a");
}

#[test]
fn a_mapping_stops_where_a_command_fails() {
    // `j` fails on the last line, so nothing is deleted.
    assert_eq!(mapped("nmap Q jdd", "|a", "Q"), "|a");
}

#[test]
fn counts_and_registers_come_before_a_mapping() {
    assert_eq!(mapped("nmap s x", "|abcd", "2s"), "|cd");
    assert_eq!(mapped("nmap 0 ^", "|abcdefghijklmn", "10l"), "abcdefghij|klmn");
    // The character after `f` is never a mapping.
    assert_eq!(mapped("nmap c x", "|abc", "fc"), "ab|c");
}

#[test]
fn held_keys_wait_for_the_next_one() {
    let mut e = Editor::with_vimrc("|", "imap jj <Esc>\nimap jkl z");
    e.press("ij");
    assert!(e.state.waiting());
    assert_eq!(e.text, "");
    e.press("k");
    e.press("a");
    assert_eq!((e.text.as_str(), e.state.waiting()), ("jka", false));
    e.press("j");
    e.wait();
    assert_eq!((e.text.as_str(), e.state.waiting()), ("jkaj", false));
    // A held key before Escape counts as typed.
    e.press("j<Esc>");
    assert_eq!(e.marked(), "jkaj|j");
    e.press(".");
    assert_eq!(e.text, "jkajjkajjj");
}

#[test]
fn the_longest_mapping_wins() {
    let rc = "nmap g x\nnmap gx dd";
    assert_eq!(mapped(rc, "|abc\nd", "gx"), "|d");
    assert_eq!(mapped(rc, "|abc\nd", "gl"), "b|c\nd");
}

#[test]
fn a_mapping_that_puts_asks_for_the_clipboard() {
    let mut e = Editor::with_vimrc("|a", "nmap <Space>p \"+p");
    e.clipboard = "é".into();
    e.press(" p");
    assert_eq!(e.text, "aé");
}

#[test]
fn a_mapping_may_run_a_command() {
    let mut e = Editor::with_vimrc("|a", "nmap <Space>w :w<CR>");
    assert_eq!(e.press(" ").key(&Key::char('w')), [EditOp::Command("w".into())]);
}

#[test]
fn what_the_file_may_hold() {
    let rc = parse_vimrc(
        "\u{feff}\" mes touches\r\n\r\n  nmap <Space>é :w<CR>\r\n:nnoremap <C-a> 0\r\nset clipboard=unnamed\r\nvmap <lt> <Bar><Bslash>\r\n",
    );
    assert!(rc.clipboard_unnamed);
    // The last one leads to keys that do not exist.
    assert_eq!((rc.mappings.len(), rc.warnings.len()), (2, 1));
    assert_eq!(rc.mappings[0].lhs, keys(" é"));
    assert_eq!(rc.mappings[0].rhs, keys(":w<CR>"));
    assert!(rc.mappings[0].recursive && !rc.mappings[1].recursive);
    assert_eq!(rc.mappings[1].lhs, [Key::ctrl('a')]);
}

#[test]
fn other_lines_warn_and_are_skipped() {
    let src = "exmap back obcommand app:go-back\nset tabstop=4\nnmap x\nnmap <Foo> x\nset clipboard=unnamedplus\n\
               iunmap jj\nnmap j gj\nnmap k gk\nnmap Q x";
    let rc = parse_vimrc(src);
    assert_eq!(rc.mappings.len(), 1);
    assert!(!rc.clipboard_unnamed);
    let lines: Vec<bool> = (1..=8).map(|n| rc.warnings[n - 1].contains(&n.to_string())).collect();
    assert_eq!((rc.warnings.len(), lines), (8, vec![true; 8]));
    assert!(rc.warnings[0].contains("exmap back"));
}

#[test]
fn a_mapping_to_unknown_keys_leaves_the_key_as_it_was() {
    let mut e = Editor::new("|a\nb");
    e.state.configure(&parse_vimrc("nmap j gj"));
    assert_eq!(e.press("j").marked(), "a\n|b");
}
