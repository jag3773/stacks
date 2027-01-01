use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let (shell, root) = (&j.shell, &j.root);
    let dir = root.join("Livres");
    fs::create_dir(&dir).unwrap();
    let note = |name: &str, front: &str| fs::write(dir.join(name), format!("---\n{front}\n---\n# {name}\n")).unwrap();
    note("Walden.md", "auteur: Thoreau\nannée: 1854   # première édition\nlu: true\nstatut: rangé");
    note("Esprit.md", "auteur: \"[[Clark]]\"\nannée: 1998\nlu: false\nstatut: en cours");
    note("Surface.md", "auteur: Carr\nannée: 2010\nlu: false\nstatut: en cours");
    let base = "filters:\n  and:\n    - file.inFolder(\"Livres\")\nviews:\n  - type: table\n    name: Tous\n    order: [file.name, auteur, année, lu]\n    sort:\n      - property: année\n        direction: ASC\n  - type: table\n    name: En cours\n    filters: statut == \"en cours\"\n    order: [file.name, statut]\n";
    let file = root.join("Livres.base");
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
    assert_eq!(drawn(cx), ["Walden|Thoreau|1854|true", "Esprit|[[Clark]]|1998|false", "Surface|Carr|2010|false"]);
    keys(cx, "alt-pagedown");
    assert_eq!(drawn(cx), ["Esprit|en cours", "Surface|en cours"]);
    keys(cx, "alt-pageup");
    assert_eq!(drawn(cx).len(), 3);
    keys(cx, "alt-up");
    assert_eq!(names(cx), ["Esprit", "Surface", "Walden"]);
    cx.simulate_input("carr");
    keys(cx, "enter");
    assert_eq!(names(cx), ["Surface"]);
    keys(cx, "escape");
    assert_eq!(drawn(cx).len(), 3);
    keys(cx, "end right right f2");
    cx.simulate_input("1855");
    keys(cx, "enter");
    let walden = |to: &str| {
        format!("---\nauteur: Thoreau\nannée: {to}   # première édition\nlu: true\nstatut: rangé\n---\n# Walden.md\n")
    };
    assert_eq!(fs::read_to_string(dir.join("Walden.md")).unwrap(), walden("1855"));
    assert_eq!(drawn(cx)[2], "Walden|Thoreau|1855|true");
    keys(cx, "right f2");
    assert_eq!(fs::read_to_string(dir.join("Walden.md")).unwrap(), walden("1855").replace("lu: true", "lu: false"));
    assert!(cx.debug_bounds("base-bar").is_none());
    keys(cx, "home space shift-down");
    let selected = list.read_with(cx, |list, _| list.selected());
    assert_eq!(selected.iter().map(|note| note.stem()).collect::<Vec<_>>(), ["Esprit", "Surface"]);
    let copy = cx.debug_bounds("base-act-copy-links").expect("the bar of the selection").center();
    cx.simulate_click(copy, gpui::Modifiers::none());
    super::super::settle(cx);
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("[[Esprit]]\n[[Surface]]"));
    keys(cx, "secondary-a");
    assert_eq!(list.read_with(cx, |list, _| list.selected().len()), 3);
    keys(cx, "escape");
    assert!(cx.debug_bounds("base-bar").is_none());
    note("Origine.md", "auteur: Darwin\nannée: 1859");
    j.settle(cx);
    super::super::settle(cx);
    assert_eq!(names(cx), ["Esprit", "Origine", "Surface", "Walden"]);
    keys(cx, "home down enter");
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(dir.join("Origine.md")));
    keys(cx, if cfg!(target_os = "macos") { "cmd-[" } else { "alt-left" });
    let back = shell.read_with(cx, |s, _| s.pane().list_view().cloned()).expect("the list is back");
    assert_eq!(back, list);
    assert_eq!(names(cx), ["Esprit", "Origine", "Surface", "Walden"], "still sorted by name");
    assert_eq!(fs::read_to_string(&file).unwrap(), base, "the base itself is never written");
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    super::super::settle(cx);
}
