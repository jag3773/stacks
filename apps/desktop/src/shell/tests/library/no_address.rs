//! A clip without a web address: what to do is said, and a button leads to where the address is typed.

use super::*;
use crate::views::library::inbox::InboxList;

const SAID: &str = "Aucune adresse web dans clip.md";

/// The property whose value is being typed in the note shown.
fn typing(shell: &Entity<Shell>, cx: &mut Cx) -> bool {
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.pane().editor.read(cx).types_properties(window, cx))
}

fn text(shell: &Entity<Shell>, cx: &mut Cx) -> String {
    shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().to_string())
}

#[gpui::test]
fn the_message_leads_to_the_address_to_type(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-message");
    settings(&root, r#"{"app": {"automations": false}}"#, cx);
    let server = crossref();
    ask(&shell, &server, cx);
    write(&root, "Inbox/clip.md", "Lu en mer.\n");
    watch(cx);
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Info, SAID, cx);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Ouvrez-le pour ajouter son adresse")));
    click("toast-offer", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("Inbox/clip.md")));
    assert!(typing(&shell, cx), "the address can be typed at once");
    // Left with nothing typed, by a click in the text as by Escape: the note keeps every byte.
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(text(&shell, cx), "Lu en mer.\n");
    // From the inbox, the button that opens it leads there too.
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    assert!(cx.debug_bounds("inbox-why-0").is_some());
    click("inbox-open", cx);
    assert!(typing(&shell, cx));
    cx.simulate_input("https://quiet.example/page");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(text(&shell, cx), "---\nurl: https://quiet.example/page\n---\nLu en mer.\n");
    assert!(server.asked().is_empty(), "nothing goes out before it is filed again: {:?}", server.asked());
    // Filed again, it goes.
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Classé", cx);
    assert!(!root.join("Inbox/clip.md").exists());
}

/// Tried by the app itself, it says the same with the same button; an address that is none is typed over.
#[gpui::test]
fn a_clip_tried_by_itself_offers_it_too(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-itself");
    let server = crossref();
    ask(&shell, &server, cx);
    let was = "---\ntitle: Ports\nurl: quiet.example\n---\nLu en mer.\n";
    write(&root, "Inbox/clip.md", was);
    by_itself("told", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Info, SAID)));
    click("toast-offer", cx);
    assert!(typing(&shell, cx));
    // A click elsewhere: nothing was typed.
    let title = shell.read_with(cx, |s, cx| gpui::Focusable::focus_handle(s.pane().editor.read(cx), cx));
    cx.update(|window, cx| window.focus(&title, cx));
    settle(cx);
    assert_eq!(text(&shell, cx), was);
    assert!(server.asked().is_empty());
}

/// Any other clip opens as it is, and a note whose clip was not tried has nothing begun in it.
#[gpui::test]
fn a_clip_that_was_not_tried_just_opens(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-plain");
    settings(&root, r#"{"app": {"automations": false}}"#, cx);
    write(&root, "Inbox/clip.md", "Lu en mer.\n");
    watch(cx);
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<InboxList>().is_some()));
    cx.simulate_keystrokes("secondary-enter");
    assert!(!typing(&shell, cx));
}
