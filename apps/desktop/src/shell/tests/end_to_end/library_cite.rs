//! Citing from the keyboard alone: as one writes, in Vim's insert mode too, then from the palette, several at once.

use super::super::library::{Cx, cite::source, settings, until};
use super::*;
use crate::views::library::cite_suggest::Cite;

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    source(root, "quist2020", "Quiet Harbours", "Ada Quist", 2020);
    source(root, "vendel1998", "Winds", "Noé Vendel", 1998);
    fs::write(root.join("Brouillon.md"), "Vu").unwrap();
    settings(root, "{}", cx);
    for _ in 0..3 {
        j.settle(cx);
    }
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Brouillon.md"), window, cx));
    settle(cx);
    let offered = |cx: &mut Cx| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).completions());

    // As one writes.
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input(" [@quiet");
    until("the source", cx, |cx| offered(cx) == ["quist2020"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(j.text(cx), "Vu [@quist2020]");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(j.text(cx), "Vu [@quiet", "one step to undo");
    cx.simulate_keystrokes("secondary-shift-z");

    // The same in Vim's insert mode; Escape after it goes back to the normal mode.
    shell.update_in(cx, |s, window, cx| s.toggle_vim(window, cx));
    cx.simulate_keystrokes("shift-a");
    cx.simulate_input(" et [@vend");
    until("the other source", cx, |cx| offered(cx) == ["vendel1998"]);
    cx.simulate_keystrokes("enter escape");
    assert_eq!(j.text(cx), "Vu [@quist2020] et [@vendel1998]");
    shell.update_in(cx, |s, window, cx| s.toggle_vim(window, cx));

    // From the palette: two sources, a page for one of them, as the settings now ask.
    settings(root, r#"{"citeAskLocator": true}"#, cx);
    cx.simulate_keystrokes("secondary-end secondary-p");
    cx.simulate_input(">insérer une citation");
    cx.simulate_keystrokes("enter");
    until("the dialog", cx, |cx| shell.read_with(cx, |s, _| s.dialog_of::<Cite>().is_some()));
    let found = |count: usize, cx: &mut Cx| {
        until("the list", cx, |cx| {
            let last: &'static str = if count > 1 { "cite-source-1" } else { "cite-source-0" };
            cx.debug_bounds(last).is_some() && (count > 1 || cx.debug_bounds("cite-source-1").is_none())
        });
    };
    found(2, cx);
    cx.simulate_input("winds");
    found(1, cx);
    cx.simulate_keystrokes("secondary-enter");
    found(2, cx);
    cx.simulate_input("quiet");
    found(1, cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_input("12-14");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let cited = "Vu [@quist2020] et [@vendel1998][@vendel1998, p. 12-14; @quist2020]";
    assert_eq!(j.text(cx).replace("pp.", "p."), cited);
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(j.text(cx), "Vu [@quist2020] et [@vendel1998]");
}
