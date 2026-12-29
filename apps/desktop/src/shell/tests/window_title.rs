//! The title of the window says what the active tab says, whatever it shows.

use super::*;

/// The title the system has, which is the tab's name too.
fn title(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> String {
    settle(cx);
    let title = cx.window_title().unwrap_or_default();
    assert_eq!(title, shell.read_with(cx, |s, cx| s.tab_name(s.active, cx)), "the tab says the same");
    title
}

#[gpui::test]
fn the_title_is_the_name_of_the_tab(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "window-title");
    fs::create_dir(root.join("Projets")).unwrap();
    fs::write(root.join("Projets/Plan.md"), "# Plan\n\n#idée\n").unwrap();
    fs::write(root.join("Prix.csv"), "a,b\n1,2\n").unwrap();
    let table = "views:\n  - type: table\n    name: Tout\n";
    fs::write(root.join("Autre.base"), table).unwrap();
    fs::write(root.join("Stacks.base"), table).unwrap();
    fs::create_dir_all(root.join(".stacks")).unwrap();
    fs::write(root.join(::library::settings::SETTINGS_PATH), r#"{"libraryBase": "Stacks.base"}"#).unwrap();
    cx.simulate_resize(size(px(1360.), px(860.)));
    watch(cx);

    // A new note takes its first line, as it is typed.
    assert_eq!(title(&shell, cx), "Nouvelle note");
    cx.simulate_input("# Courses");
    assert_eq!(title(&shell, cx), "Courses");

    // Files, whatever opens them; the library's list is not called by its file.
    for (file, name) in
        [("Projets/Plan.md", "Plan"), ("Prix.csv", "Prix"), ("Autre.base", "Autre"), ("Stacks.base", "Bibliothèque")]
    {
        shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join(file), window, cx));
        assert_eq!(title(&shell, cx), name, "{file}");
    }

    // The pages that are not files.
    shell.update_in(cx, |s, window, cx| s.open_listing(root.join("Projets"), window, cx));
    assert_eq!(title(&shell, cx), "Projets");
    shell.update_in(cx, |s, window, cx| s.open_settings(None, window, cx));
    assert_eq!(title(&shell, cx), "Réglages");
    shell.update_in(cx, |s, window, cx| s.tool_to_tab(Mode::Graph, window, cx));
    assert_eq!(title(&shell, cx), "Graphe");
    shell.update_in(cx, |s, window, cx| s.tool_to_tab(Mode::Calendar, window, cx));
    assert_eq!(title(&shell, cx), "Calendrier");
    shell.update_in(cx, |s, window, cx| s.open_health(window, cx));
    assert_eq!(title(&shell, cx), "Santé du coffre");
    shell.update_in(cx, |s, window, cx| s.open_library_health(window, cx));
    assert_eq!(title(&shell, cx), "Santé de la bibliothèque");

    // Back to a tab: its name again.
    shell.update_in(cx, |s, window, cx| s.open_from_nav(&root.join("Projets/Plan.md"), window, cx));
    assert_eq!(title(&shell, cx), "Plan");
}

/// With no vault there is no tab: the app's name.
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
