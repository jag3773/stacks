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

/// A dialog where nothing was typed or chosen closes with a click beside it, and not with one in it. A form stays.
#[gpui::test]
fn a_click_beside_a_dialog_closes_one_that_holds_nothing(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "dialog-beside");
    let open: [fn(&mut Shell, &mut Window, &mut Context<Shell>); 4] =
        [Shell::show_inbox, Shell::review_duplicates, Shell::show_tablet, Shell::show_library];
    let shown = |cx: &mut Cx| shell.read_with(cx, |s, _| s.dialog.is_some());
    let beside = |cx: &mut Cx| {
        cx.simulate_click(point(px(4.), px(4.)), gpui::Modifiers::none());
        settle(cx);
    };
    for open in open {
        shell.update_in(cx, open);
        settle(cx);
        let card = ["dialog-inbox", "dialog-duplicates", "dialog-report", "dialog-ask"];
        let card = card.into_iter().find_map(|id| cx.debug_bounds(id)).expect("the card");
        cx.simulate_click(card.origin + point(px(6.), px(6.)), gpui::Modifiers::none());
        assert!(shown(cx), "a click in the card");
        beside(cx);
        assert!(!shown(cx));
        cx.simulate_input("a");
    }
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string()), "aaaa", "the keys are back");
    shell.update_in(cx, |s, window, cx| s.new_reference("Ports calmes", "", window, cx));
    settle(cx);
    beside(cx);
    assert!(shown(cx), "what was typed is not lost by a click");
}

/// By hand, the DOI of a source that is there: the form says it and keeps what was typed.
#[gpui::test]
fn a_source_typed_by_hand_that_is_there_is_not_lost(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "dialog-there");
    write(&root, "References/quist2020.md", "---\ncitekey: quist2020\ntitle: Calme\ndoi: 10.5555/quiet\n---\n");
    watch(cx);
    let had = fs::read_to_string(root.join("References/quist2020.md")).unwrap();
    shell.update_in(cx, |s, window, cx| s.new_reference("10.5555/quiet", "Ada Quist", window, cx));
    settle(cx);
    cx.simulate_input("Un long titre tapé");
    cx.simulate_keystrokes("enter");
    let form = shell.read_with(cx, |s, _| s.dialog_of::<NewReference>()).unwrap();
    until("said", cx, |cx| {
        form.read_with(cx, |form, _| matches!(&form.step, Step::Failed(why) if why.contains("quist2020")))
    });
    assert!(cx.debug_bounds("dialog-new-reference").is_some());
    assert_eq!(fs::read_to_string(root.join("References/quist2020.md")).unwrap(), had);
    // Corrected, it can be filed; else that note is one click away.
    cx.simulate_input(" encore");
    settle(cx);
    assert!(cx.debug_bounds("reference-open").is_none());
    cx.simulate_keystrokes("enter");
    until("said again", cx, |cx| cx.debug_bounds("reference-open").is_some());
    click("reference-open", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    let shown = shell.read_with(cx, |s, _| s.pane().path.clone());
    assert_eq!(shown, Some(root.join("References/quist2020.md")));
}

/// « Enter by hand » from the inbox, given up, goes back to the inbox.
#[gpui::test]
fn by_hand_given_up_goes_back_to_the_inbox(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "dialog-inbox");
    write(&root, "Inbox/note.pdf", "x");
    watch(cx);
    shell.update_in(cx, |s, window, cx| {
        let known = Default::default();
        s.describe_source(&known, Some(store::VaultPath::new("Inbox/note.pdf").unwrap()), window, cx);
    });
    settle(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<crate::views::library::inbox::InboxList>().is_some()));
}

/// A short text typed over a long one is seen from its start: the field forgets how far the long one had moved it.
#[gpui::test]
fn a_short_text_typed_over_a_long_one_is_seen_whole(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "field-scroll");
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input(&"x".repeat(300));
    let query = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).find_fields().unwrap().0);
    let scrolled = |cx: &mut Cx| {
        cx.update(|window, _| window.refresh());
        settle(cx);
        query.read_with(cx, |field, _| field.scrolled())
    };
    let (long, width) = (scrolled(cx), cx.debug_bounds("find-query").unwrap().size.width);
    assert!(long > width);
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("10.12");
    assert_eq!(scrolled(cx), px(0.));
    // Still too long, it shows as much of its end as fits.
    cx.simulate_input(&"y".repeat(300));
    let long = scrolled(cx);
    cx.simulate_keystrokes("backspace backspace backspace");
    assert!(scrolled(cx) < long && scrolled(cx) > width);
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
