//! The vault's `.obsidian.vimrc`: read, never written; its mappings, and the keys they hold.

use super::properties::{Window, open};
use super::vim::{mode, place, status, switch};
use super::*;

/// A window whose vault holds this vimrc.
fn with_vimrc<'a>(cx: &'a mut TestAppContext, name: &str, text: &str, rc: &str) -> Window<'a> {
    let mut w = open(cx, name, text);
    fs::write(w.root.join(".obsidian.vimrc"), rc).unwrap();
    let root = w.root.to_path_buf();
    w.shell.update(w.cx, |s, cx| s.load_vimrc(&root, cx));
    w.settle();
    w
}

#[gpui::test]
fn the_vimrc_is_read_and_never_written(cx: &mut TestAppContext) {
    let rc =
        "exmap back obcommand app:go-back\nnmap j gj\nimap jj <Esc>\nnmap <Space>w :w<CR>\nset clipboard=unnamed\n";
    let mut w = with_vimrc(cx, "vim-rc", "un deux\ntrois\n", rc);
    let told = |w: &mut Window| -> Vec<String> {
        w.shell.read_with(w.cx, |s, _| s.toasts.iter().map(|t| t.text.to_string()).collect())
    };
    assert!(told(&mut w).is_empty(), "nothing is said to someone who does not use Vim keys");
    switch(&mut w);
    let said = told(&mut w);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(".obsidian.vimrc") && said[0].contains("exmap back"), "{said:?}");
    w.shell.update(w.cx, |s, _| s.toasts.clear());
    switch(&mut w);
    switch(&mut w);
    assert!(told(&mut w).is_empty(), "said once");
    place(&mut w, 0);
    w.typed("j");
    assert_eq!(w.caret(), 8);
    w.typed("ix");
    w.typed("jj");
    assert_eq!((w.text().as_str(), mode(&mut w)), ("un deux\nxtrois\n", "Normal"));
    w.typed(" w");
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "un deux\nxtrois\n");
    // The unnamed register is the clipboard.
    w.typed("ggyw");
    assert_eq!(w.cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("un "));
    w.cx.write_to_clipboard(ClipboardItem::new_string("a\r\nb".into()));
    w.typed("P");
    assert_eq!(w.text(), "a\nbun deux\nxtrois\n");
    assert_eq!(fs::read_to_string(w.root.join(".obsidian.vimrc")).unwrap(), rc);
}

#[gpui::test]
fn a_held_key_is_let_go_after_a_second(cx: &mut TestAppContext) {
    let mut w = with_vimrc(cx, "vim-wait", "un\n", "imap jk <Esc>\nnmap Y y$\n");
    switch(&mut w);
    place(&mut w, 0);
    w.typed("ij");
    assert_eq!((w.text().as_str(), status(&mut w).2.as_str()), ("un\n", "j"), "held, and shown");
    w.cx.executor().advance_clock(Duration::from_millis(900));
    w.settle();
    assert_eq!(w.text(), "un\n");
    w.cx.executor().advance_clock(Duration::from_millis(200));
    w.settle();
    assert_eq!((w.text().as_str(), mode(&mut w)), ("jun\n", "Insertion"));
    w.typed("k");
    assert_eq!(w.text(), "jkun\n", "too late for the mapping");
    // A key held when another tab opens lands in its note; one held when the tab closes, too.
    w.typed("j");
    let other = w.root.join("Autre.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&other, window, cx));
    w.cx.executor().advance_clock(Duration::from_secs(3));
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "jkjun\n");
    w.shell.update_in(w.cx, |s, window, cx| s.focus_pane(0, window, cx));
    w.settle();
    place(&mut w, 0);
    assert_eq!(mode(&mut w), "Insertion", "no key was typed in the other note: this one is as it was left");
    w.typed("j");
    w.shell.update_in(w.cx, |s, window, cx| s.close_tabs(&[0], None, window, cx));
    w.settle();
    assert_eq!(fs::read_to_string(&w.note).unwrap(), "jjkjun\n");
}
