use super::*;
use platform::config;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    cx.simulate_input("# Test");
    let counts =
        |cx: &mut gpui::VisualTestContext| shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, _| e.counts()));
    assert_eq!(counts(cx), "1 word · 6 characters");
    cx.simulate_keystrokes("shift-left shift-left");
    assert_eq!(counts(cx), "Selection: 1 word · 2 characters");
    cx.simulate_keystrokes("right");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("1. unit");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter enter");
    cx.simulate_input("[] task");
    cx.simulate_keystrokes("secondary-enter enter");
    cx.simulate_input("next");
    cx.simulate_keystrokes("tab");
    assert_eq!(text(cx), "# Test\n1. unit\n2. two\n- [x] task\n    - [ ] next");
    cx.simulate_keystrokes("secondary-z");
    assert_eq!(text(cx), "# Test\n1. unit\n2. two\n- [x] task\n- [ ] next");

    cx.executor().advance_clock(SAVED);
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(root.join("Test.md")).unwrap(), text(cx));

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("crs");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "# Courses\n\n- math #campus\n");

    let recent = shell.read_with(cx, |s, _| s.recent.clone());
    assert_eq!(recent, [root.join("Courses.md"), root.join("Test.md")]);
    assert_eq!(config::load_config(), (Some(root.to_path_buf()), recent));
    let names = shell.read_with(cx, |s, _| s.by_recency().iter().map(|n| n.name.clone()).collect::<Vec<_>>());
    assert_eq!(names, ["Courses", "Test", "Plan"]);

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("two");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).starts_with("# Test\n1. unit\n2. two"));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("math campus");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "# Courses\n\n- math #campus\n");

    shell.update(cx, |s, _| s.update = Some(update::Release { version: "9.9.9".into(), ..Default::default() }));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("for updates");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.prefs.updates == Updates::Off && s.update.is_none()));
    assert!(config::load(config::File::Settings).contains("updates=off\n"));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("for updates");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.prefs.updates == Updates::Install));
    assert!(!config::load(config::File::Settings).contains("updates"));

    let release = update::Release { version: "9.9.9".into(), asset: Some("file:///absent".into()) };
    shell.update(cx, |s, _| s.update = Some(release));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("update stacks");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(shell.read_with(cx, |s, _| !s.updating && s.told(Tone::Failed, "Update failed")));
    shell.update(cx, |s, _| (s.update, s.toasts) = (None, Vec::new()));

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("updates now");
    cx.simulate_keystrokes("enter");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Busy, "Checking for updates")));
    let version = |v: &str| Ok(update::Release { version: v.into(), ..Default::default() });
    shell.update(cx, |s, cx| s.checked(version(env!("CARGO_PKG_VERSION")), cx));
    assert!(
        shell.read_with(cx, |s, _| s.update.is_none() && s.told(Tone::Done, "up to date") && !s.told(Tone::Busy, ""))
    );
    shell.update(cx, |s, cx| s.checked(Err(update::Silence::Offline), cx));
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "GitHub")));
    shell.update(cx, |s, cx| s.checked(version("9.9.9"), cx));
    assert!(
        shell.read_with(cx, |s, _| !s.told(Tone::Busy, "") && s.update.as_ref().is_some_and(|r| r.version == "9.9.9"))
    );
    shell.update(cx, |s, _| (s.update, s.toasts) = (None, Vec::new()));

    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("[[te");
    cx.simulate_keystrokes("enter");
    assert!(text(cx).ends_with("[[Test]]"));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("Ideas");
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "# Ideas\n\n");
    assert!(root.join("Ideas.md").is_file());
    assert!(fs::read_to_string(root.join("Courses.md")).unwrap().ends_with("[[Test]]"));
}
