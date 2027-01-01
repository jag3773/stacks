use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let dir = root.join("Classics");
    fs::create_dir(&dir).unwrap();
    let note = |name: &str, front: &str| fs::write(dir.join(name), format!("---\n{front}\n---\n# {name}\n")).unwrap();
    note("Walden.md", "author: Thoreau\ndébut: 1854   # first edition\nread: true\nstatus: shelved");
    note("Mind.md", "author: \"[[Clark]]\"\ndébut: 1998\nread: false\nstatus: in progress");
    note("Surface.md", "author: Carr\ndébut: 2010\nread: false\nstatus: in progress");
    let base = "filters:\n  and:\n    - file.inFolder(\"Classics\")\nviews:\n  - type: table\n    name: All\n    order: [file.name, author, début, read]\n    sort:\n      - property: début\n        direction: ASC\n  - type: table\n    name: In progress\n    filters: status == \"in progress\"\n    order: [file.name, status]\n";
    let file = root.join("Classics.base");
    fs::write(&file, base).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&file, window, cx));
    super::super::settle(cx);
    let list = shell.read_with(cx, |s, _| s.pane().list_view().cloned().expect("the list is shown"));
    let drawn = |cx: &mut gpui::VisualTestContext| list.read_with(cx, |list, _| list.drawn());
    let names = |cx: &mut gpui::VisualTestContext| {
        drawn(cx).iter().map(|row| row.split('|').next().unwrap().to_string()).collect::<Vec<_>>()
    };
    let keys = |cx: &mut gpui::VisualTestContext, keys: &str| {
        cx.simulate_keystrokes(keys);
        super::super::settle(cx);
    };
    assert_eq!(drawn(cx), ["Walden|Thoreau|1854|true", "Mind|[[Clark]]|1998|false", "Surface|Carr|2010|false"]);
    keys(cx, "alt-pagedown");
    assert_eq!(drawn(cx), ["Mind|in progress", "Surface|in progress"]);
    keys(cx, "alt-pageup");
    assert_eq!(drawn(cx).len(), 3);
    keys(cx, "alt-up");
    assert_eq!(names(cx), ["Mind", "Surface", "Walden"]);
    cx.simulate_input("carr");
    keys(cx, "enter");
    assert_eq!(names(cx), ["Surface"]);
    keys(cx, "escape");
    assert_eq!(drawn(cx).len(), 3);
    keys(cx, "end right right f2");
    cx.simulate_input("1855");
    keys(cx, "enter");
    let walden = |to: &str| {
        format!("---\nauthor: Thoreau\ndébut: {to}   # first edition\nread: true\nstatus: shelved\n---\n# Walden.md\n")
    };
    assert_eq!(fs::read_to_string(dir.join("Walden.md")).unwrap(), walden("1855"));
    assert_eq!(drawn(cx)[2], "Walden|Thoreau|1855|true");
    keys(cx, "right f2");
    assert_eq!(fs::read_to_string(dir.join("Walden.md")).unwrap(), walden("1855").replace("read: true", "read: false"));
    assert!(cx.debug_bounds("base-bar").is_none());
    keys(cx, "home space shift-down");
    let selected = list.read_with(cx, |list, _| list.selected());
    assert_eq!(selected.iter().map(|note| note.stem()).collect::<Vec<_>>(), ["Mind", "Surface"]);
    let copy = cx.debug_bounds("base-act-copy-links").expect("the bar of the selection").center();
    cx.simulate_click(copy, gpui::Modifiers::none());
    super::super::settle(cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("[[Mind]]\n[[Surface]]"));
    keys(cx, "secondary-a");
    assert_eq!(list.read_with(cx, |list, _| list.selected().len()), 3);
    keys(cx, "escape");
    assert!(cx.debug_bounds("base-bar").is_none());
    note("Origin.md", "author: Darwin\ndébut: 1859");
    j.settle(cx);
    super::super::settle(cx);
    assert_eq!(names(cx), ["Mind", "Origin", "Surface", "Walden"]);
    keys(cx, "home down enter");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(dir.join("Origin.md")));
    keys(cx, if cfg!(target_os = "macos") { "cmd-[" } else { "alt-left" });
    let back = shell.read_with(cx, |s, _| s.pane().list_view().cloned()).expect("the list is back");
    assert_eq!(back, list);
    assert_eq!(names(cx), ["Mind", "Origin", "Surface", "Walden"], "still sorted by name");
    assert_eq!(fs::read_to_string(&file).unwrap(), base, "the base itself is never written");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    super::super::settle(cx);
}
