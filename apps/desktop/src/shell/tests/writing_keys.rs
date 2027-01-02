use super::properties::open;
use super::*;

#[gpui::test]
#[cfg(target_os = "macos")]
fn cmd_delete_erases_to_the_start_of_the_line(cx: &mut TestAppContext) {
    let mut w = open(cx, "cmd-delete", "primary\na word now");
    w.keys("secondary-end left left left left cmd-backspace");
    assert_eq!((w.text().as_str(), w.caret()), ("primary\n now", 8));
    w.keys("secondary-z");
    assert_eq!(w.text(), "primary\na word now");
    w.keys("secondary-end home cmd-backspace");
    assert_eq!(w.text(), "primarya word now");
    w.keys("secondary-end shift-left shift-left cmd-backspace");
    assert_eq!(w.text(), "primarya word n");
}

#[gpui::test]
fn a_change_from_outside_can_be_undone_and_what_came_before(cx: &mut TestAppContext) {
    let mut w = open(cx, "undo-outside", "one\n");
    w.keys("secondary-end");
    w.typed("me");
    assert_eq!(w.saved(), "one\nme");
    fs::write(&w.note, "one\nme\nthem").unwrap();
    w.shell.update(w.cx, |s, cx| s.rescan(cx));
    w.settle();
    assert_eq!(w.text(), "one\nme\nthem");
    w.keys("secondary-z");
    assert_eq!(w.text(), "one\nme", "first, what came from outside");
    w.keys("secondary-z");
    assert_eq!(w.text(), "one\n", "then what was typed before it");
    w.keys("secondary-shift-z secondary-shift-z");
    assert_eq!(w.text(), "one\nme\nthem");
    let other = w.root.join("Andy Clark.md");
    w.shell.update_in(w.cx, |s, window, cx| s.open(&other, window, cx));
    w.settle();
    let text = w.text();
    w.keys("secondary-z");
    assert_eq!(w.text(), text);
}

#[gpui::test]
fn a_new_table_keeps_away_from_the_text(cx: &mut TestAppContext) {
    let mut w = open(cx, "table-apart", "");
    for (text, picked) in [("before\n\nafter", "before\n"), ("before\nafter", "before"), ("before after", "before")] {
        w.pick(text, picked);
        w.keys("right");
        w.typed(if picked == "before\n" { "/table" } else { " /table" });
        w.keys("enter enter");
        let shown = w.text();
        let lines: Vec<&str> = shown.lines().collect();
        let first = lines.iter().position(|l| l.starts_with('|')).unwrap();
        let last = lines.iter().rposition(|l| l.starts_with('|')).unwrap();
        assert_eq!((lines[first - 1], lines[last + 1]), ("", ""), "{shown:?}");
        assert_eq!((lines[0].trim(), lines.last().unwrap().trim()), ("before", "after"), "{shown:?}");
    }
}

#[gpui::test]
fn no_table_goes_in_a_code_block(cx: &mut TestAppContext) {
    let text = "```\ncode\n```\n\nend";
    let mut w = open(cx, "table-code", text);
    w.pick(text, "code");
    w.click("format-10");
    w.keys("enter");
    assert!(w.told("No table in a code block"));
    assert!(!w.text().contains('|'), "{:?}", w.text());
}
