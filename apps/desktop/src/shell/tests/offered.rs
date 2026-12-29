//! The completion list: typing opens it, moving through a finished text does not.

use super::properties::{Window, open};
use super::*;

fn offered(w: &mut Window) -> Vec<String> {
    w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).completions())
}

fn click(w: &mut Window, at: usize) {
    let at = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(at)).unwrap();
    w.cx.simulate_click(at, gpui::Modifiers::none());
    w.settle();
}

#[gpui::test]
fn only_typing_opens_the_list(cx: &mut TestAppContext) {
    let text = "voir [[Autre]] ici\n\nsuite";
    let mut w = open(cx, "offered", text);
    let inside = text.find("Autre").unwrap() + 2;
    click(&mut w, inside);
    assert_eq!((w.caret(), offered(&mut w)), (inside, vec![]), "a click in a finished link");
    w.keys("right");
    assert_eq!(offered(&mut w), Vec::<String>::new(), "nor the arrows");
    // Down is a move, not a choice in a list that does not show.
    w.keys("down");
    assert!(w.caret() > text.find('\n').unwrap());
    w.keys("enter");
    click(&mut w, inside);
    w.typed("t");
    w.keys("backspace");
    assert_eq!(offered(&mut w), ["Autre"], "typing in it does");
    w.keys("left");
    assert_eq!(offered(&mut w), Vec::<String>::new());
    // A `/` or an `@` left in the text, the same.
    w.pick("dire /h1", "dire");
    w.keys("end");
    assert_eq!(offered(&mut w), Vec::<String>::new());
    // A command that starts a link goes on with its list.
    w.pick("mot", "mot");
    w.typed("/link");
    w.keys("enter");
    assert!(offered(&mut w).contains(&"Autre".to_string()));
}

#[gpui::test]
fn a_code_block_waits_for_its_code(cx: &mut TestAppContext) {
    let mut w = open(cx, "slash-code", "");
    w.typed("/code");
    w.keys("enter");
    w.typed("let a;");
    assert_eq!(w.text(), "```\nlet a;\n```");
}
