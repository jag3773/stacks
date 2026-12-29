//! How long a message with a button is there, and what happens to the messages under the pointer: nothing.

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

/// Where the message that says `text` is drawn.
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

/// What offers to undo is there twelve seconds at least; what only tells goes after four, as before.
#[gpui::test]
fn a_message_with_a_button_stays_twelve_seconds(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-button");
    shell.update(cx, |s, cx| {
        s.say(Tone::Done, "fait", cx);
        s.say_with(Tone::Done, "à la corbeille", put_back("a"), cx);
    });
    secs(cx, 5);
    assert_eq!(said(&shell, cx), ["à la corbeille"]);
    secs(cx, 6);
    assert_eq!(said(&shell, cx), ["à la corbeille"]);
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

/// The pointer over the messages: none leaves, none moves, whatever ends or arrives. Gone, the time left runs again.
#[gpui::test]
fn the_messages_hold_still_under_the_pointer(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-pointer");
    shell.update(cx, |s, cx| {
        s.say_with(Tone::Done, "un", put_back("un"), cx);
        s.say_with(Tone::Done, "deux", put_back("deux"), cx);
        s.say(Tone::Failed, "raté", cx);
        s.say(Tone::Done, "fait", cx);
    });
    secs(cx, 2);
    let before = ["un", "deux"].map(|text| card(&shell, cx, text));
    point_at(cx, before[1].center());
    secs(cx, 120);
    assert_eq!(said(&shell, cx), ["un", "deux", "raté", "fait"], "time does not run");
    // From one to the next, across the space between them.
    point_at(cx, point(before[1].center().x, before[1].top() - px(3.)));
    secs(cx, 60);
    assert_eq!(said(&shell, cx).len(), 4);
    // Escape takes the failure away, and another message arrives: those there keep their places.
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "trois", put_back("trois"), cx));
    assert_eq!(said(&shell, cx), ["un", "deux", "fait", "trois"]);
    let now = ["un", "deux"].map(|text| card(&shell, cx, text));
    assert_eq!(now, before);
    assert!(card(&shell, cx, "trois").bottom() <= before[0].top(), "over the others, and not in their place");
    // One that is closed leaves its place empty: a second click does not reach another message.
    let gone = before[1].origin + point(px(14.), px(14.));
    point_at(cx, gone);
    cx.simulate_click(gone, Modifiers::none());
    assert_eq!(said(&shell, cx), ["un", "fait", "trois"]);
    cx.simulate_click(gone, Modifiers::none());
    assert_eq!(said(&shell, cx), ["un", "fait", "trois"]);
    assert_eq!(card(&shell, cx, "un"), before[0]);
    // The pointer goes away: they close up, in their order, and two of the four seconds of « fait » were left.
    point_at(cx, point(px(5.), px(5.)));
    assert!(card(&shell, cx, "un").top() > before[0].top());
    assert!(card(&shell, cx, "trois").top() > card(&shell, cx, "un").top());
    secs(cx, 1);
    assert_eq!(said(&shell, cx), ["un", "fait", "trois"]);
    secs(cx, 2);
    assert_eq!(said(&shell, cx), ["un", "trois"]);
    secs(cx, 8);
    assert_eq!(said(&shell, cx), ["trois"], "ten seconds were left, and twelve for the last one");
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

/// The pointer leaves the window from there: the time runs again too.
#[gpui::test]
fn the_time_runs_again_when_the_pointer_leaves_the_window(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-window");
    shell.update(cx, |s, cx| s.say_with(Tone::Done, "un", put_back("un"), cx));
    let at = card(&shell, cx, "un").center();
    point_at(cx, at);
    secs(cx, 60);
    assert_eq!(said(&shell, cx), ["un"]);
    cx.simulate_event(gpui::MouseExitEvent { position: at, pressed_button: None, modifiers: Modifiers::none() });
    secs(cx, 13);
    assert!(said(&shell, cx).is_empty());
}

/// A save that fails again and again under the pointer says it in one place: no empty place is left, no message climbs.
#[gpui::test]
fn a_failure_said_again_under_the_pointer_keeps_its_place(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-again");
    shell.update(cx, |s, cx| {
        s.say(Tone::Failed, "disque plein : a", cx);
        s.say(Tone::Failed, "disque plein : b", cx);
        s.say_with(Tone::Done, "un", put_back("un"), cx);
    });
    let texts = ["disque plein : a", "disque plein : b", "un"];
    let before = texts.map(|text| card(&shell, cx, text));
    point_at(cx, before[2].center());
    secs(cx, 11);
    for _ in 0..10 {
        shell.update(cx, |s, cx| texts[..2].iter().for_each(|text| s.say(Tone::Failed, *text, cx)));
        cx.executor().advance_clock(SAVED);
    }
    assert_eq!(texts.map(|text| card(&shell, cx, text)), before);
    // Another note is saved in between, or Escape is pressed: it comes back where it was.
    for _ in 0..3 {
        shell.update(cx, |s, _| s.calm());
        settle(cx);
        shell.update(cx, |s, cx| texts[..2].iter().for_each(|text| s.say(Tone::Failed, *text, cx)));
        assert_eq!(texts.map(|text| card(&shell, cx, text)), before);
    }
    // The pointer goes away: the failure has its whole time from the last time it was said.
    point_at(cx, point(px(5.), px(5.)));
    secs(cx, 11);
    assert_eq!(said(&shell, cx).len(), 3);
    secs(cx, 2);
    assert!(said(&shell, cx).is_empty());
}

/// Without the pointer too: it stays where it is among the others, and its time starts again.
#[gpui::test]
fn a_failure_said_again_has_its_time_from_the_start(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "stay-time");
    shell.update(cx, |s, cx| {
        s.say(Tone::Failed, "disque plein", cx);
        s.say_with(Tone::Done, "un", put_back("un"), cx);
    });
    secs(cx, 8);
    shell.update(cx, |s, cx| s.say(Tone::Failed, "disque plein", cx));
    assert_eq!(said(&shell, cx), ["disque plein", "un"]);
    secs(cx, 8);
    assert_eq!(said(&shell, cx), ["disque plein"]);
    secs(cx, 5);
    assert!(said(&shell, cx).is_empty());
}
