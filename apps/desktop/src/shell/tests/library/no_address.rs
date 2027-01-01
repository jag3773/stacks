use super::*;
use crate::views::library::inbox::InboxList;

const SAID: &str = "Aucune adresse web dans clip.md";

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
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(text(&shell, cx), "Lu en mer.\n");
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
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Classé", cx);
    assert!(!root.join("Inbox/clip.md").exists());
}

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
    let title = shell.read_with(cx, |s, cx| gpui::Focusable::focus_handle(s.pane().editor.read(cx), cx));
    cx.update(|window, cx| window.focus(&title, cx));
    settle(cx);
    assert_eq!(text(&shell, cx), was);
    assert!(server.asked().is_empty());
}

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

fn led_to_it(was: &str, shell: &Entity<Shell>, root: &Path, cx: &mut Cx) {
    settings(root, r#"{"app": {"automations": false}}"#, cx);
    write(root, "Inbox/clip.md", was);
    watch(cx);
    cx.simulate_keystrokes("secondary-alt-i");
    settle(cx);
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Info, SAID, cx);
    click("toast-offer", cx);
    assert!(typing(shell, cx), "the address can be typed at once: {was:?}");
}

#[gpui::test]
fn the_address_takes_the_place_of_nothing(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-source");
    led_to_it("---\nsource: The Economist\n---\nLu en mer.\n", &shell, &root, cx);
    cx.simulate_input("https://quiet.example/page");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let now = "---\nsource: The Economist\nurl: https://quiet.example/page\n---\nLu en mer.\n";
    assert_eq!(text(&shell, cx), now);
}

#[gpui::test]
fn a_box_asked_for_is_not_checked(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-box");
    let was = "---\nsource: true\n---\nLu en mer.\n";
    write(&root, "clip.md", was);
    watch(cx);
    shell.update_in(cx, |s, window, cx| {
        s.open(&root.join("clip.md"), window, cx);
        s.pane().editor.update(cx, |editor, cx| editor.ask_property("source".into(), cx));
    });
    settle(cx);
    assert_eq!(text(&shell, cx), was);
    let keys = shell.update_in(cx, |s, window, cx| {
        s.pane().editor.read(cx).property_card().is_some_and(|card| card.read(cx).has_keys(window, cx))
    });
    assert!(keys);
    shell.update_in(cx, |s, window, cx| s.pane().editor.update(cx, |editor, cx| editor.add_property(window, cx)));
    settle(cx);
    cx.simulate_input("source");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(text(&shell, cx), was);
}

#[gpui::test]
fn a_clip_that_ends_with_its_properties_has_a_place_for_it(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "clip-bare");
    for (name, was, now) in [
        ("nouvelle", "---\ntitle: Ports\n---", "---\ntitle: Ports\nurl: https://quiet.example/page\n---"),
        ("vide", "---\nurl:\n---", "---\nurl: https://quiet.example/page\n---"),
    ] {
        let file = root.join(format!("{name}.md"));
        fs::write(&file, was).unwrap();
        watch(cx);
        let ask = |cx: &mut Cx| {
            shell.update_in(cx, |s, window, cx| {
                s.open(&file, window, cx);
                s.pane().editor.update(cx, |editor, cx| editor.ask_property("url".into(), cx));
            });
            settle(cx);
            let field = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).property_card().is_some());
            assert!(field, "{name}: the card is drawn");
            assert!(typing(&shell, cx), "{name}");
        };
        ask(cx);
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert_eq!(text(&shell, cx), was);
        let held = shell.update_in(cx, |s, window, cx| s.pane().editor.read(cx).has_keys(window, cx));
        assert!(held, "{name}: the note has the keys");
        ask(cx);
        cx.simulate_input("https://quiet.example/page");
        cx.simulate_keystrokes("enter");
        settle(cx);
        assert_eq!(text(&shell, cx), now);
        let held = shell.update_in(cx, |s, window, cx| s.pane().editor.read(cx).has_keys(window, cx));
        assert!(held, "{name}: the note has the keys");
    }
}
