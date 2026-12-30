//! Keys of the note, and what they do can be undone.

use super::properties::open;
use super::*;

/// Cmd+Delete erases to the start of the line, as everywhere on a Mac.
#[gpui::test]
#[cfg(target_os = "macos")]
fn cmd_delete_erases_to_the_start_of_the_line(cx: &mut TestAppContext) {
    let mut w = open(cx, "cmd-delete", "premier\nun mot ici");
    w.keys("secondary-end left left left left cmd-backspace");
    assert_eq!((w.text().as_str(), w.caret()), ("premier\n ici", 8));
    w.keys("secondary-z");
    assert_eq!(w.text(), "premier\nun mot ici");
    // At the start of the line there is only the line break left to erase; a selection goes, and only it.
    w.keys("secondary-end home cmd-backspace");
    assert_eq!(w.text(), "premierun mot ici");
    w.keys("secondary-end shift-left shift-left cmd-backspace");
    assert_eq!(w.text(), "premierun mot i");
}

/// The note rewritten by another program comes in without losing what can be undone.
#[gpui::test]
fn a_change_from_outside_can_be_undone_and_what_came_before(cx: &mut TestAppContext) {
    let mut w = open(cx, "undo-outside", "un\n");
    w.keys("secondary-end");
    w.typed("moi");
    assert_eq!(w.saved(), "un\nmoi");
    fs::write(&w.note, "un\nmoi\neux").unwrap();
    w.shell.update(w.cx, |s, cx| s.rescan(cx));
    w.settle();
    assert_eq!(w.text(), "un\nmoi\neux");
    w.keys("secondary-z");
    assert_eq!(w.text(), "un\nmoi", "first, what came from outside");
    w.keys("secondary-z");
    assert_eq!(w.text(), "un\n", "then what was typed before it");
    w.keys("secondary-shift-z secondary-shift-z");
    assert_eq!(w.text(), "un\nmoi\neux");
    // Another note has a history of its own.
    let other = w.root.join("Andy Clark.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&other, window, cx));
    w.settle();
    let text = w.text();
    w.keys("secondary-z");
    assert_eq!(w.text(), text);
}

/// A table is put on lines of its own: blank ones keep it from the text around it.
#[gpui::test]
fn a_new_table_keeps_away_from_the_text(cx: &mut TestAppContext) {
    let mut w = open(cx, "table-apart", "");
    for (text, picked) in [("avant\n\nsuite", "avant\n"), ("avant\nsuite", "avant"), ("avant suite", "avant")] {
        w.pick(text, picked);
        w.keys("right");
        w.typed(if picked == "avant\n" { "/table" } else { " /table" });
        w.keys("enter enter");
        let shown = w.text();
        let lines: Vec<&str> = shown.lines().collect();
        let first = lines.iter().position(|l| l.starts_with('|')).unwrap();
        let last = lines.iter().rposition(|l| l.starts_with('|')).unwrap();
        assert_eq!((lines[first - 1], lines[last + 1]), ("", ""), "{shown:?}");
        assert_eq!((lines[0].trim(), lines.last().unwrap().trim()), ("avant", "suite"), "{shown:?}");
    }
}

/// In a code block, a table would be code: the button of the bar says so instead.
#[gpui::test]
fn no_table_goes_in_a_code_block(cx: &mut TestAppContext) {
    let text = "```\ncode\n```\n\nfin";
    let mut w = open(cx, "table-code", text);
    w.pick(text, "code");
    w.click("format-10");
    w.keys("enter");
    assert!(w.told("Pas de tableau dans un bloc de code"));
    assert!(!w.text().contains('|'), "{:?}", w.text());
}
