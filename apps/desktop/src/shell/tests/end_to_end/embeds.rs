use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let text = |cx: &mut gpui::VisualTestContext| j.text(cx);
    let embeds =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).embeds_shown());
    let section =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).first_section(cx));
    let note = |name: &str| root.join(format!("{name}.md"));
    let open = |cx: &mut gpui::VisualTestContext, path: &Path| {
        shell.update_in(cx, |s, window, cx| s.open_from_nav(path, window, cx));
        cx.run_until_parked();
    };
    let project = "---\ntags: [x]\n---\n# Thesis\n\nIntro.\n\n## Objective\n\n- fast\n- simple ^obj\n\n### Décor\n\ndécor.\n\n## Contacts\n\nZoë.\n";
    fs::write(note("Thesis emb"), project).unwrap();
    let week = "# Weekly\n\n![[Thesis emb#Objective]]\n\nbefore ![[Thesis emb#Contacts]] after\n\n![[Thesis emb#^obj]]\n\n![[Thesis emb#Absent]]\n\n![[Thesis emb#^zzz]]\n\n![[Stranger emb]]\n\n![[Thesis emb]]\n\nend\n";
    fs::write(note("Weekly emb"), week).unwrap();
    j.settle(cx);
    open(cx, &note("Weekly emb"));
    let shown = embeds(cx);
    let written: Vec<&str> = shown.iter().map(|(w, ..)| w.as_str()).collect();
    assert_eq!(
        written,
        [
            "Thesis emb#Objective",
            "Thesis emb#^obj",
            "Thesis emb#Absent",
            "Thesis emb#^zzz",
            "Stranger emb",
            "Thesis emb"
        ]
    );
    let messages: Vec<Option<&str>> = shown.iter().map(|(_, m, _)| m.as_deref()).collect();
    assert_eq!(
        messages,
        [None, None, Some("heading not found"), Some("block not found"), Some("note not found"), None]
    );
    assert!(shown[0].2 > 100. && shown[1].2 > 20. && shown[2].2 == 0.);
    assert_eq!(section(cx).as_deref(), Some("## Objective\n\n- fast\n- simple ^obj\n\n### Décor\n\ndécor."));
    assert_eq!(text(cx), week);
    fs::write(note("Loop emb"), "# Loop\n\n![[Loop emb]]\n\n![[Other emb]]\n").unwrap();
    fs::write(note("Other emb"), "# Other\n\n![[Loop emb]]\n").unwrap();
    for (name, depth) in [("A1", "A2"), ("A2", "A3"), ("A3", "A4"), ("A4", "A5")] {
        fs::write(note(&format!("{name} emb")), format!("# {name}\n\n![[{depth} emb]]\n")).unwrap();
    }
    fs::write(note("A5 emb"), "# A5\n\nend\n").unwrap();
    j.settle(cx);
    open(cx, &note("Loop emb"));
    let looped = embeds(cx);
    assert_eq!(looped[0], ("Loop emb".to_string(), Some("circular embed".to_string()), 0.));
    assert!(looped[1].1.is_none(), "{looped:?}");
    open(cx, &note("A1 emb"));
    let chain = shell.read_with(cx, |s, cx| {
        let mut found = Vec::new();
        let editor = s.pane().editor.read(cx);
        fn walk(e: &Editor, cx: &gpui::App, found: &mut Vec<Option<String>>) {
            for (_, message, _) in e.embeds_shown() {
                found.push(message);
            }
            if let Some(child) = e.first_child(cx) {
                walk(child.read(cx), cx, found);
            }
        }
        walk(editor, cx, &mut found);
        found
    });
    assert_eq!(chain, [None, None, None, Some("embedded too deep".to_string())], "{chain:?}");
    open(cx, &note("Weekly emb"));
    fs::write(note("Thesis emb"), project.replace("- fast", "- fast\n- again")).unwrap();
    shell.update(cx, |s, cx| s.flush(cx));
    cx.run_until_parked();
    assert!(section(cx).is_some_and(|s| s.contains("- again")), "{:?}", section(cx));
    fs::write(note("Thesis emb"), project.replace("## Objective", "## Aims")).unwrap();
    shell.update(cx, |s, cx| s.flush(cx));
    cx.run_until_parked();
    assert_eq!(embeds(cx)[0].1.as_deref(), Some("heading not found"));
    fs::write(note("Thesis emb"), project).unwrap();
    shell.update(cx, |s, cx| s.flush(cx));
    cx.run_until_parked();
    assert_eq!(embeds(cx)[0].1, None);
    let points = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).embed_points());
    let none = gpui::Modifiers::none();
    cx.simulate_click(points[0].1, none);
    let at_contacts = |cx: &mut gpui::VisualTestContext, heading: &str| {
        let opened = shell.read_with(cx, |s, cx| {
            (s.pane().path.clone(), s.pane().editor.read(cx).caret(), s.pane().editor.read(cx).text().to_string())
        });
        (opened.0, opened.2[opened.1..].starts_with(heading))
    };
    assert_eq!(at_contacts(cx, "## Objective"), (Some(note("Thesis emb")), true));
    let back = if cfg!(target_os = "macos") { "cmd-[" } else { "alt-left" };
    cx.simulate_keystrokes(back);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(note("Weekly emb")));
    let points = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).embed_points());
    cx.simulate_event(gpui::MouseDownEvent {
        position: points[1].0,
        modifiers: none,
        button: MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    assert_eq!(at_contacts(cx, "simple ^obj").0, Some(note("Thesis emb")));
    cx.simulate_keystrokes(back);
    cx.simulate_click(points[0].0, none);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(note("Weekly emb")));
    let line = week.find("![[Thesis emb#Objective]]").unwrap();
    assert_eq!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).caret()), line + "![[Thesis emb#Objective]]".len());
    cx.simulate_keystrokes("alt-enter");
    assert_eq!(at_contacts(cx, "## Objective"), (Some(note("Thesis emb")), true));
    cx.simulate_keystrokes(back);
    fs::write(note("Draft emb"), "# Draft\n").unwrap();
    j.settle(cx);
    open(cx, &note("Draft emb"));
    j.load(cx, "![[Thesis emb#Contacts]]", 24);
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "![[Thesis emb#Contacts]]\n");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(note("Draft emb")));
    j.load(cx, "![[photo.png]]\n\n```\n![[Thesis emb]]\n```\n\n[[Thesis emb]]\n\n- ![[Thesis emb]]\n", 0);
    assert_eq!(embeds(cx), []);
    j.typed(cx, "![[Thesis emb#", 14);
    let offered =
        |cx: &mut gpui::VisualTestContext| shell.read_with(cx, |s, cx| s.pane().editor.read(cx).completions());
    assert_eq!(offered(cx), ["#Thesis", "#Objective", "#Décor", "#Contacts"]);
    cx.simulate_input("d");
    assert_eq!(offered(cx), ["#Décor"]);
    cx.simulate_keystrokes("enter");
    assert_eq!(text(cx), "![[Thesis emb#Décor]]");
    j.typed(cx, "![[Thesis emb#^", 15);
    assert_eq!(offered(cx), ["#^obj"]);
    j.typed(cx, "[[Stranger emb#", 15);
    assert!(offered(cx).is_empty());
    open(cx, &note("Thesis emb"));
    let at = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().find("Objective").unwrap());
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(at, cx)));
    cx.simulate_keystrokes(
        "shift-right shift-right shift-right shift-right shift-right shift-right shift-right shift-right shift-right",
    );
    cx.simulate_input("Aims");
    shell.update(cx, |s, cx| s.flush(cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    let follows = fs::read_to_string(note("Weekly emb")).unwrap();
    assert!(follows.contains("![[Thesis emb#Aims]]") && !follows.contains("#Objective"), "{follows}");
    let at = shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().find("Aims").unwrap());
    shell.update(cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(at, cx)));
    cx.simulate_keystrokes("shift-right shift-right shift-right shift-right");
    cx.simulate_keystrokes("backspace");
    shell.update(cx, |s, cx| s.flush(cx));
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    assert!(
        fs::read_to_string(note("Weekly emb")).unwrap().contains("![[Thesis emb#Aims]]"),
        "an emptied heading renames nothing"
    );
}
