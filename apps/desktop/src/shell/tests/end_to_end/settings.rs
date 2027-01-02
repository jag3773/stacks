use super::*;
use platform::config;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let shell = &j.shell;
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    cx.simulate_keystrokes("secondary-shift-c");
    let clipboard = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(clipboard.as_deref(), Some("# Ideas\n\n"));

    cx.simulate_keystrokes("f1");
    assert!(shell.read_with(cx, |s, _| s.help.open));
    let rows = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.help_rows(cx).into_iter().flat_map(|(_, rows)| rows).collect::<Vec<_>>())
    };
    let all = rows(cx).len();
    cx.simulate_input("cOmment");
    let found = rows(cx);
    assert!(!found.is_empty() && found.len() < all, "{found:?}");
    assert!(found.iter().all(|row| logic::lang::fold(row.effect).contains("comment")), "{found:?}");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("shift+f");
    assert!(rows(cx).iter().any(|row| row.keys == keys::show("secondary-shift-f")));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("zzz");
    assert!(rows(cx).is_empty());
    assert_eq!(text(cx), "# Ideas\n\n", "nothing is typed in the note");
    cx.simulate_keystrokes("escape");
    assert!(shell.read_with(cx, |s, _| s.help.open));
    assert_eq!(rows(cx).len(), all);
    cx.simulate_keystrokes("escape");
    assert!(!shell.read_with(cx, |s, _| s.help.open));
    cx.simulate_input("ok");
    assert_eq!(text(cx), "# Ideas\n\nok");

    let (mode, panel) = shell.read_with(cx, |s, _| s.panel_view());
    let keys_of = |cx: &mut gpui::VisualTestContext, action: &str| {
        let row = rows(cx).into_iter().find(|row| row.action == Some(action)).unwrap();
        (row.keys, row.changed)
    };
    let editing = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| s.help.edit.as_ref().map(|edit| (edit.action, edit.issue.clone())))
    };
    let graph = keys::show("secondary-g");
    cx.simulate_keystrokes("f1");
    cx.simulate_input("graph of the notes");
    assert_eq!(keys_of(cx, "nav::ShowGraph"), (graph.clone(), false));
    cx.simulate_keystrokes("down enter");
    assert_eq!(editing(cx), Some(("nav::ShowGraph", None)));
    cx.simulate_keystrokes("a");
    assert!(matches!(editing(cx), Some((_, Some(KeyIssue::Refused(_))))));
    assert_eq!(
        shell.read_with(cx, |s, cx| s.help.find.as_ref().unwrap().read(cx).text().to_string()),
        "graph of the notes",
        "the key is not typed"
    );
    cx.simulate_keystrokes("enter");
    assert!(matches!(editing(cx), Some((_, Some(KeyIssue::Refused(_))))));
    cx.simulate_keystrokes("secondary-shift-u");
    assert_eq!(editing(cx), None);
    assert_eq!(keys_of(cx, "nav::ShowGraph"), (keys::show("secondary-shift-u"), true));
    assert_eq!(config::load(config::File::Keys), "nav::ShowGraph=secondary-shift-u\n");
    cx.simulate_keystrokes("escape escape");
    assert!(!shell.read_with(cx, |s, _| s.help.open));
    cx.simulate_keystrokes("secondary-e");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.mode()), nav::Mode::Tree);
    cx.simulate_keystrokes("secondary-g");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.mode()), nav::Mode::Tree);
    cx.simulate_keystrokes("secondary-shift-u");
    assert_eq!(shell.read_with(cx, |s, _| s.nav.mode()), nav::Mode::Graph);
    cx.simulate_keystrokes("f1");
    cx.simulate_input("graph of the notes");
    cx.simulate_keystrokes("down enter secondary-p");
    assert_eq!(editing(cx), Some(("nav::ShowGraph", Some(KeyIssue::Taken(vec!["app::OpenPalette"])))));
    assert!(shell.read_with(cx, |s, _| s.palette.is_none()));
    assert_eq!(keys_of(cx, "nav::ShowGraph").0, keys::show("secondary-shift-u"));
    cx.simulate_keystrokes("enter");
    assert_eq!(editing(cx), None);
    assert_eq!(keys_of(cx, "nav::ShowGraph"), (keys::show("secondary-p"), true));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input("filter by #tag");
    assert_eq!(keys_of(cx, "app::OpenPalette"), (String::new(), true));
    cx.simulate_keystrokes("escape escape secondary-e secondary-p");
    assert_eq!(shell.read_with(cx, |s, _| (s.nav.mode(), s.palette.is_none())), (nav::Mode::Graph, true));
    cx.simulate_keystrokes("f1");
    cx.simulate_input("graph of the notes");
    cx.simulate_keystrokes("down enter backspace");
    assert_eq!(keys_of(cx, "nav::ShowGraph"), (String::new(), true));
    cx.simulate_keystrokes("enter escape");
    assert_eq!((editing(cx), shell.read_with(cx, |s, _| s.help.open)), (None, true));
    assert_eq!(rows(cx).len(), 1, "the search did not move");
    let at = cx.debug_bounds("key-nav::ShowGraph").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(editing(cx), Some(("nav::ShowGraph", None)));
    cx.simulate_keystrokes("escape");
    let at = cx.debug_bounds("key-reset-nav::ShowGraph").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert_eq!(keys_of(cx, "nav::ShowGraph"), (graph, false));
    assert_eq!(config::load(config::File::Keys), "app::OpenPalette=\n");
    let at = cx.debug_bounds("keys-reset").unwrap().center();
    cx.simulate_click(at, gpui::Modifiers::none());
    assert!(shell.read_with(cx, |s, _| s.changes.is_empty()));
    assert_eq!(config::load(config::File::Keys), "");
    cx.simulate_keystrokes("escape escape secondary-p");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()));
    cx.simulate_keystrokes("escape");
    shell.update(cx, |s, cx| {
        s.show_panel(mode, panel, cx);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(text(cx), "# Ideas\n\nok");

    let look = |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, _| (s.prefs.theme.clone(), s.theme.bg));
    let system = look(cx);
    cx.dispatch_action(ChooseTheme);
    cx.simulate_input("drac");
    assert_eq!(look(cx), ("Dracula".to_string(), Hsla::from(gpui::rgb(0x282a36))));
    cx.simulate_keystrokes("escape");
    assert_eq!(look(cx), system);
    cx.dispatch_action(ChooseTheme);
    cx.simulate_keystrokes("down down enter");
    assert_eq!(look(cx), ("Stacks Light".to_string(), Hsla::from(gpui::rgb(0xffffff))));
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("code font");
    cx.simulate_keystrokes("enter");
    cx.simulate_input("systemui");
    cx.simulate_keystrokes("enter");
    assert_eq!(shell.read_with(cx, |s, _| s.theme.mono), ".SystemUIFont");
    cx.simulate_keystrokes("secondary-= secondary-= secondary--");
    assert_eq!(shell.read_with(cx, |s, _| s.theme.size), 17.);
    assert_eq!(
        config::load(config::File::Settings),
        "theme=Stacks Light\nfont=\nmono=.SystemUIFont\nsize=17\nrename=on\n"
    );
    cx.simulate_keystrokes("secondary-0");
    assert_eq!(shell.read_with(cx, |s, _| s.theme.size), 16.);
    cx.simulate_input("!");
    assert_eq!(text(cx), "# Ideas\n\nok!");
}
