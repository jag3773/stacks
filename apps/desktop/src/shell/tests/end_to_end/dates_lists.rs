use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let tomorrow = date_name(logic::dates::day_of(logic::dates::day_number(today()) + 1));
    j.load(cx, "", 0);
    cx.simulate_input("see @tom");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), format!("see [[{tomorrow}]]"));
    j.load(cx, "", 0);
    cx.simulate_input("@2026-11-02");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "[[2026-11-02]]");
    j.load(cx, "", 0);
    cx.simulate_input("a@tom");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "a@tom\n");
    j.load(cx, "look https://a.b/c here", 9);
    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("my doc");
    assert_eq!(text(cx), "look [my doc](https://a.b/c) here");
    let view = cx.update(|window, _| window.viewport_size());
    cx.simulate_mouse_down(point(view.width / 2., view.height / 2.), MouseButton::Right, gpui::Modifiers::none());
    assert!(shell.read_with(cx, |s, _| s.menu.as_ref().is_some_and(|m| m.text() == Some(&None))));
    cx.simulate_keystrokes("escape");
    assert!(shell.read_with(cx, |s, _| s.menu.is_none()));
    cx.simulate_mouse_down(point(view.width / 2., view.height / 2.), MouseButton::Right, gpui::Modifiers::none());
    cx.write_to_clipboard(ClipboardItem::new_string(" !".into()));
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Paste, None, window, cx));
    cx.run_until_parked();
    assert!(text(cx).contains(" !") && text(cx).replace(" !", "") == "look [my doc](https://a.b/c) here");
    let link = Link::Url("https://a.b/c".into());
    shell.update_in(cx, |s, window, cx| {
        s.menu = Some(nav::Menu::in_text(point(px(0.), px(0.)), Some(link), false));
        s.menu_do(nav::Do::CopyAddress, None, window, cx)
    });
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("https://a.b/c"));
    j.load(cx, "", 0);
    cx.write_to_clipboard(ClipboardItem::new_string("https://a.b".into()));
    cx.simulate_keystrokes("secondary-k");
    cx.simulate_input("here");
    assert_eq!(text(cx), "[here](https://a.b)");
    j.load(cx, "one\ntwo\nthree\n\nend", 0);
    cx.simulate_keystrokes("shift-down shift-down shift-end");
    for want in [
        "- one\n- two\n- three\n\nend",
        "1. one\n2. two\n3. three\n\nend",
        "- [ ] one\n- [ ] two\n- [ ] three\n\nend",
        "one\ntwo\nthree\n\nend",
    ] {
        cx.simulate_keystrokes("secondary-shift-b");
        assert_eq!(text(cx), want);
    }
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).selected() == "one\ntwo\nthree"));
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Numbered, None, window, cx));
    assert_eq!(text(cx), "1. one\n2. two\n3. three\n\nend");
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("into a task list");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "- [ ] one\n- [ ] two\n- [ ] three\n\nend");
    shell.update_in(cx, |s, window, cx| s.menu_do(nav::Do::Tasks, None, window, cx));
    assert_eq!(text(cx), "one\ntwo\nthree\n\nend");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), "- [ ] one\n- [ ] two\n- [ ] three\n\nend");
    j.load(cx, "# T\n\n```\na\n```\nb", 0);
    cx.simulate_keystrokes("secondary-shift-b");
    assert_eq!(text(cx), "# T\n\n```\na\n```\nb");
    cx.simulate_keystrokes("secondary-end secondary-shift-b");
    assert_eq!(text(cx), "# T\n\n```\na\n```\n- b");
}
