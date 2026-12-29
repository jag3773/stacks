//! What every dialog does: it holds the keys, one at a time, and gives them back.

use super::*;
use crate::views::library::{ask::Ask, dialog::Step, new_reference::NewReference, report::Report};

/// Tab goes round inside the dialog, both ways, and never to the page under it.
#[gpui::test]
fn tab_stays_in_the_dialog(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-tab");
    shell.update_in(cx, |s, window, cx| s.new_reference("", "", window, cx));
    settle(cx);
    let form = shell.read_with(cx, |s, _| s.dialog_of::<NewReference>()).unwrap();
    let title = |cx: &mut Cx| shell.update_in(cx, |_, window, cx| form.focus_handle(cx).is_focused(window));
    assert!(title(cx), "the first field has the keys");
    for key in ["tab", "shift-tab"] {
        let mut round = 0;
        loop {
            cx.simulate_keystrokes(key);
            settle(cx);
            round += 1;
            let inside = shell.update_in(cx, |s, window, cx| s.dialog_area.contains_focused(window, cx));
            assert!(inside, "{key} {round}");
            if title(cx) {
                break;
            }
            assert!(round < 60, "{key} never comes back");
        }
        // Twelve kinds or more, the authors, the date, the identifier, two buttons.
        assert!(round > 15, "{key}: {round} stops");
    }
}

/// The keys go back to what had them, also after one dialog opened another, and the page stays as it was.
#[gpui::test]
fn the_keys_come_back_after_a_dialog(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-back");
    cx.simulate_input("un");
    cx.simulate_keystrokes("secondary-shift-a");
    settle(cx);
    // A click on the page beside the card changes nothing.
    cx.simulate_click(point(px(4.), px(4.)), gpui::Modifiers::none());
    settle(cx);
    click("dialog-by-hand", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<NewReference>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    cx.simulate_input(" deux");
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()), "un deux");
}

/// A question says what it does, says why it failed without going away, and does nothing twice while it works.
#[gpui::test]
fn a_question_stays_until_it_is_answered(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-ask");
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    shell.update_in(cx, |s, window, cx| {
        let act = move |this: &mut Shell, _: &mut Window, cx: &mut Context<Shell>| {
            count.set(count.get() + 1);
            this.answer_step(Step::Running("En cours".into()), cx);
        };
        s.question("Ranger ?", &["Une ligne."], "Ranger", act, window, cx);
    });
    cx.simulate_keystrokes("enter enter");
    settle(cx);
    assert_eq!(asked.get(), 1);
    shell.update(cx, |s, cx| s.answer_step(Step::Failed("Le disque est plein.".into()), cx));
    settle(cx);
    assert!(cx.debug_bounds("dialog-error").is_some());
    click("dialog-cancel", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_none()));
}

/// A command that a vault brings is not let run by a key pressed once too often: its button must be reached.
#[gpui::test]
fn enter_alone_does_not_allow_a_vaults_command(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-risky");
    let allowed = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = allowed.clone();
    shell.update_in(cx, |s, window, cx| {
        let act = move |_: &mut Shell, _: &mut Window, _: &mut Context<Shell>| count.set(count.get() + 1);
        s.risky_question("Lancer ?", &["rm"], act, window, cx);
    });
    cx.simulate_keystrokes("enter enter");
    settle(cx);
    assert_eq!(allowed.get(), 0);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some()), "the question stays");
    // Cancel, then Allow.
    press_button(2, cx);
    assert_eq!(allowed.get(), 1);
}

/// A report is copied whole, whatever it shows.
#[gpui::test]
fn a_report_is_copied_whole(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-report");
    let lines: Vec<String> = (0..250).map(|n| format!("note {n}")).collect();
    shell.update_in(cx, |s, window, cx| {
        let report =
            Report { title: "Export".into(), line: "250 notes".into(), sections: vec![("Non lues".into(), lines)] };
        s.show_report(report, window, cx);
    });
    click("dialog-copy", cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text())).unwrap();
    assert!(copied.starts_with("# Export\n\n250 notes\n\n## Non lues\n\n- note 0\n") && copied.contains("- note 249"));
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
}
