use super::*;

fn title(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> String {
    settle(cx);
    let title = cx.window_title().unwrap_or_default();
    assert_eq!(title, shell.read_with(cx, |s, cx| s.tab_name(s.active, cx)), "the tab says the same");
    title
}

#[gpui::test]
fn the_title_is_the_name_of_the_tab(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "window-title");
    fs::create_dir(root.join("Projects")).unwrap();
    fs::write(root.join("Projects/Plan.md"), "# Plan\n\n#café\n").unwrap();
    fs::write(root.join("Prices.csv"), "a,b\n1,2\n").unwrap();
    let table = "views:\n  - type: table\n    name: All\n";
    fs::write(root.join("Other.base"), table).unwrap();
    fs::write(root.join("Stacks.base"), table).unwrap();
    fs::create_dir_all(root.join(".stacks")).unwrap();
    fs::write(root.join(::library::settings::SETTINGS_PATH), r#"{"libraryBase": "Stacks.base"}"#).unwrap();
    cx.simulate_resize(size(px(1360.), px(860.)));
    watch(cx);

    assert_eq!(title(&shell, cx), "New note");
    cx.simulate_input("# Shopping");
    assert_eq!(title(&shell, cx), "Shopping");

    for (file, name) in
        [("Projects/Plan.md", "Plan"), ("Prices.csv", "Prices"), ("Other.base", "Other"), ("Stacks.base", "Library")]
    {
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join(file), window, cx));
        assert_eq!(title(&shell, cx), name, "{file}");
    }

    shell.update_in(cx, |s, window, cx| s.open_listing(root.join("Projects"), window, cx));
    assert_eq!(title(&shell, cx), "Projects");
    shell.update_in(cx, |s, window, cx| s.open_settings(None, window, cx));
    assert_eq!(title(&shell, cx), "Settings");
    shell.update_in(cx, |s, window, cx| s.tool_to_tab(Mode::Graph, window, cx));
    assert_eq!(title(&shell, cx), "Graph");
    shell.update_in(cx, |s, window, cx| s.tool_to_tab(Mode::Calendar, window, cx));
    assert_eq!(title(&shell, cx), "Calendar");
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    assert_eq!(title(&shell, cx), "Vault health");
    shell.update_in(cx, |s, window, cx| s.open_library_health(window, cx));
    assert_eq!(title(&shell, cx), "Library health");

    shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join("Projects/Plan.md"), window, cx));
    assert_eq!(title(&shell, cx), "Plan");
}

#[gpui::test]
fn the_welcome_page_has_the_name_of_the_app(cx: &mut TestAppContext) {
    let root = TempDir::new("title-welcome");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (_shell, cx) = cx.add_window_view(|window, cx| Shell::new(None, Vec::new(), window, cx));
    settle(cx);
    assert_eq!(cx.window_title().as_deref(), Some("Stacks"));
}
