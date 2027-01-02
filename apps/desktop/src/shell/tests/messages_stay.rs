use super::*;
use gpui::{Bounds, Modifiers, Point};

type Cx = gpui::VisualTestContext;

fn secs(cx: &mut Cx, n: u64) {
    cx.executor().advance_clock(Duration::from_secs(n));
    settle(cx);
}

fn said(shell: &Entity<Shell>, cx: &mut Cx) -> Vec<String> {
    settle(cx);
    shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.clone()).collect())
}

fn card(shell: &Entity<Shell>, cx: &mut Cx, text: &str) -> Bounds<Pixels> {
    settle(cx);
    let id = shell.read_with(cx, |s, _| s.toasts.iter().find(|t| t.text == text).map(|t| t.id)).expect("the message");
    cx.debug_bounds(format!("toast-card-{id}").leak()).unwrap()
}

fn point_at(cx: &mut Cx, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    settle(cx);
}

fn put_back(name: &str) -> Option<Undo> {
    Some(Undo::PutBack(name.into(), name.into()))
}

#[gpui::test]
fn a_message_with_a_button_stays_twelve_seconds(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-button");
    shell.update(cx, |s, cx| {
        s.say(Tone::Done, "done", cx);
        s.say_with(Tone::Done, "in the trash", put_back("a"), cx);
    });
    secs(cx, 5);
    assert_eq!(said(&shell, cx), ["in the trash"]);
    secs(cx, 6);
    assert_eq!(said(&shell, cx), ["in the trash"]);
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

#[gpui::test]
fn the_messages_hold_still_under_the_pointer(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-pointer");
    shell.update(cx, |s, cx| {
        s.say_with(Tone::Done, "one", put_back("one"), cx);
        s.say_with(Tone::Done, "two", put_back("two"), cx);
        s.say(Tone::Failed, "failed", cx);
        s.say(Tone::Done, "done", cx);
    });
    secs(cx, 2);
    let before = ["one", "two"].map(|text| card(&shell, cx, text));
    point_at(cx, before[1].center());
    secs(cx, 120);
    assert_eq!(said(&shell, cx), ["one", "two", "failed", "done"], "time does not run");
    point_at(cx, point(before[1].center().x, before[1].top() - px(3.)));
    secs(cx, 60);
    assert_eq!(said(&shell, cx).len(), 4);
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "three", put_back("three"), cx));
    assert_eq!(said(&shell, cx), ["one", "two", "done", "three"]);
    let now = ["one", "two"].map(|text| card(&shell, cx, text));
    assert_eq!(now, before);
    assert!(card(&shell, cx, "three").bottom() <= before[0].top(), "over the others, and not in their place");
    let gone = before[1].origin + point(px(14.), px(14.));
    point_at(cx, gone);
    cx.simulate_click(gone, Modifiers::none());
    assert_eq!(said(&shell, cx), ["one", "done", "three"]);
    cx.simulate_click(gone, Modifiers::none());
    assert_eq!(said(&shell, cx), ["one", "done", "three"]);
    assert_eq!(card(&shell, cx, "one"), before[0]);
    point_at(cx, point(px(5.), px(5.)));
    assert!(card(&shell, cx, "one").top() > before[0].top());
    assert!(card(&shell, cx, "three").top() > card(&shell, cx, "one").top());
    secs(cx, 1);
    assert_eq!(said(&shell, cx), ["one", "done", "three"]);
    secs(cx, 2);
    assert_eq!(said(&shell, cx), ["one", "three"]);
    secs(cx, 8);
    assert_eq!(said(&shell, cx), ["three"], "ten seconds were left, and twelve for the last one");
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

#[gpui::test]
fn the_time_runs_again_when_the_pointer_leaves_the_window(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-window");
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "one", put_back("one"), cx));
    let at = card(&shell, cx, "one").center();
    point_at(cx, at);
    secs(cx, 60);
    assert_eq!(said(&shell, cx), ["one"]);
    cx.simulate_event(gpui::MouseExitEvent { position: at, pressed_button: None, modifiers: Modifiers::none() });
    secs(cx, 13);
    assert!(said(&shell, cx).is_empty());
}

#[gpui::test]
fn a_failure_said_again_under_the_pointer_keeps_its_place(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-again");
    shell.update(cx, |s, cx| {
        s.say(Tone::Failed, "disk full: a", cx);
        s.say(Tone::Failed, "disk full: b", cx);
        s.say_with(Tone::Done, "one", put_back("one"), cx);
    });
    let texts = ["disk full: a", "disk full: b", "one"];
    let before = texts.map(|text| card(&shell, cx, text));
    point_at(cx, before[2].center());
    secs(cx, 11);
    for _ in 0..10 {
        shell.update(cx, |s, cx| texts[..2].iter().for_each(|text| s.say(Tone::Failed, *text, cx)));
        cx.executor().advance_clock(SAVED);
    }
    assert_eq!(texts.map(|text| card(&shell, cx, text)), before);
    for _ in 0..3 {
        shell.update(cx, |s, _| s.calm());
        settle(cx);
        shell.update(cx, |s, cx| texts[..2].iter().for_each(|text| s.say(Tone::Failed, *text, cx)));
        assert_eq!(texts.map(|text| card(&shell, cx, text)), before);
    }
    point_at(cx, point(px(5.), px(5.)));
    secs(cx, 11);
    assert_eq!(said(&shell, cx).len(), 3);
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

#[gpui::test]
fn a_failure_said_again_has_its_time_from_the_start(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-time");
    shell.update(cx, |s, cx| {
        s.say(Tone::Failed, "disk full", cx);
        s.say_with(Tone::Done, "one", put_back("one"), cx);
    });
    secs(cx, 8);
    shell.update(cx, |s, cx| s.say(Tone::Failed, "disk full", cx));
    assert_eq!(said(&shell, cx), ["disk full", "one"]);
    secs(cx, 8);
    assert_eq!(said(&shell, cx), ["disk full"]);
    secs(cx, 5);
    assert!(said(&shell, cx).is_empty());
}
