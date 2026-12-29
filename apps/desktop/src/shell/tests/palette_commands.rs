//! The palette offers the commands of the command table: the vault and the help even when nothing is
//! typed, the others when searched for by what they do.

use super::*;

fn shows(cx: &mut gpui::VisualTestContext, action: &str) -> bool {
    cx.debug_bounds(leak(format!("command-{action}"))).is_some()
}

#[gpui::test]
fn the_palette_lists_the_table_s_commands(cx: &mut TestAppContext) {
    let root = TempDir::new("palette-commands");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (_shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-p");
    cx.run_until_parked();
    // Nothing typed: the two pinned ones, and no other.
    assert!(shows(cx, "app::OpenVault") && shows(cx, "app::ToggleHelp"));
    assert!(!shows(cx, "app::OpenTerminal") && !shows(cx, "app::NewDiagram"));
    for (typed, action) in [
        ("terminal", "app::OpenTerminal"),
        ("kanban", "app::NewBoard"),
        ("corbeille", "app::RestoreTrash"),
        ("santé", "app::VaultHealth"),
        ("health", "app::VaultHealth"),
        ("importer", "app::ImportDiagram"),
        ("cloner", "app::CloneVault"),
        ("capture", "app::SetUpCapture"),
        ("sauvegarder", "app::BackupVault"),
        ("git", "app::SyncVault"),
        ("propos", "app::ToggleHelp"),
        ("schéma", "app::NewDiagram"),
        ("plan", "app::Outline"),
    ] {
        cx.simulate_keystrokes("secondary-a backspace");
        cx.simulate_input(typed);
        cx.run_until_parked();
        assert!(shows(cx, action), "{typed:?} does not offer {action}");
    }
    cx.simulate_keystrokes("escape");
}

#[gpui::test]
fn enter_on_the_whole_name_of_a_command_runs_it(cx: &mut TestAppContext) {
    let root = TempDir::new("palette-whole-name");
    let _config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), Vec::new(), window, cx));
    cx.run_until_parked();
    // Its whole name, and the word that says it best.
    for typed in ["réglages de la Bibliothèque", "bibliothèque"] {
        cx.simulate_keystrokes("secondary-p");
        cx.simulate_input(typed);
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(shell.read_with(cx, |shell, _| shell.notes.is_empty()), "{typed:?} made a note");
    }
    // « Bibliothèque » asked for the list, there is none yet, and Enter accepts to make it.
    assert!(!root.join("Stacks.base").exists());
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert!(root.join("Stacks.base").exists());
}

/// « graph » is in « bibliographie » too: the command that has a word starting with what is typed comes first.
#[gpui::test]
fn a_word_that_starts_with_what_is_typed_comes_first(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "palette-order");
    settle(cx);
    cx.simulate_keystrokes("secondary-shift-p");
    cx.simulate_input("graph");
    settle(cx);
    assert!(shows(cx, "nav::ShowGraph"));
    cx.simulate_keystrokes("enter");
    settle(cx);
    let said = shell.read_with(cx, |s, _| s.toasts.iter().map(|t| t.text.to_string()).collect::<Vec<_>>());
    assert!(shell.read_with(cx, |s, _| s.tool_shown(nav::Mode::Graph)), "Enter ran another command: {said:?}");
}

/// The words typed are looked for in the name of a command and in its other names together, and what answers to all
/// of them comes before « Créer »: Enter does not make a stray note. A note whose name has the words stays first.
#[gpui::test]
fn a_command_that_answers_to_every_word_comes_before_a_new_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-words");
    fs::write(root.join("Ajouter une source au jardin.md"), "# Ajouter une source au jardin\n").unwrap();
    // Its letters are those of « réglages », scattered.
    fs::write(root.join("Résumé glacé des pages lues.md"), "# Résumé glacé des pages lues\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    let count = shell.read_with(cx, |s, _| s.notes.len());
    let runs = |cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, cx| s.palette.as_ref().map(|p| p.read(cx).runs()).unwrap_or_default())
    };
    // « Ajouter une référence », whose other names are « source doi isbn ».
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("source ajouter");
    settle(cx);
    assert_eq!(runs(cx), ["app::AddSource"]);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_some()), "Enter opens « Ajouter une référence »");
    cx.simulate_keystrokes("escape");
    settle(cx);
    // The settings too, though they are listed when nothing is typed, and before a note that only has the letters.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("réglages");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.pane().settings()), "Enter opens the settings");
    assert_eq!(shell.read_with(cx, |s, _| s.notes.len()), count, "no note was made");
    // The words are in the name of a note: it is first.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input("ajouter une source");
    settle(cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("Ajouter une source au jardin.md")));
}

/// The settings, the templates and the updates are found among the commands (F10) as in the palette.
#[gpui::test]
fn the_command_palette_finds_what_the_palette_finds(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "palette-extras");
    settle(cx);
    for keys in ["secondary-p", "f10"] {
        for (typed, key) in [
            ("police", "font"),
            ("largeur de page", "page"),
            ("animations", "motion"),
            ("mise à jour", "check-update"),
            ("mises à jour", "toggle-updates"),
            ("insérer un modèle", "template-insert"),
        ] {
            cx.simulate_keystrokes(keys);
            cx.simulate_input(typed);
            settle(cx);
            assert!(shows(cx, key), "{keys}: {typed:?} does not offer {key}");
            cx.simulate_keystrokes("escape");
        }
    }
    cx.simulate_keystrokes("f10");
    cx.simulate_input("largeur de page");
    cx.simulate_keystrokes("enter");
    settle(cx);
    let first = shell.read_with(cx, |s, cx| s.palette.as_ref().and_then(|p| p.read(cx).choice_at(0)));
    assert!(first.is_some(), "Enter lists the widths");
}

/// The palette stays in the window whatever its size. Its list scrolls with the wheel, and follows the arrows.
#[gpui::test]
fn the_palette_fits_the_window_and_its_list_scrolls(cx: &mut TestAppContext) {
    let (_root, _shell, cx, _config) = start(cx, "palette-scroll");
    let bounds = |cx: &mut gpui::VisualTestContext, name: &'static str| {
        cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not drawn"))
    };
    for (width, height) in [(860., 720.), (860., 400.), (420., 560.)] {
        cx.simulate_resize(size(px(width), px(height)));
        cx.simulate_keystrokes("f10");
        cx.executor().advance_clock(Duration::from_millis(400));
        settle(cx);
        let (panel, foot) = (bounds(cx, "palette-panel"), bounds(cx, "palette-footer"));
        assert!(panel.bottom() <= px(height) && foot.bottom() <= panel.bottom(), "{height}: {panel:?}, {foot:?}");
        let list = bounds(cx, "palette-list");
        assert!(list.bottom() <= foot.top() + px(0.5), "{list:?} over {foot:?}");
        let within = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            cx.debug_bounds(name)
                .is_some_and(|row| row.top() >= list.top() - px(0.5) && row.bottom() <= list.bottom() + px(0.5))
        };
        let wheel = |cx: &mut gpui::VisualTestContext, by: f32| {
            cx.simulate_event(gpui::ScrollEvent {
                position: list.center(),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(by))),
                ..Default::default()
            });
            settle(cx);
        };
        // The last command is out of sight: the wheel brings it, then the arrow (up from the first is the last).
        assert!(!within(cx, "command-check-update"));
        wheel(cx, -100_000.);
        assert!(within(cx, "command-check-update"), "{height}: the wheel does not reach the end");
        wheel(cx, 100_000.);
        assert!(!within(cx, "command-check-update"));
        cx.simulate_keystrokes("up");
        settle(cx);
        assert!(within(cx, "command-check-update"), "{height}: the list does not follow the arrows");
        cx.simulate_keystrokes("down");
        settle(cx);
        assert!(!within(cx, "command-check-update"), "{height}: back to the first");
        cx.simulate_keystrokes("escape");
        settle(cx);
    }
}

/// A vault without a server: the sync button says what sync is and what it needs, and Esc changes nothing.
#[gpui::test]
fn the_sync_says_what_it_needs(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-sync");
    for width in [420., 860.] {
        cx.simulate_resize(size(px(width), px(720.)));
        shell.update_in(cx, |s, window, cx| s.git_sync(window, cx));
        cx.executor().advance_clock(Duration::from_millis(400));
        settle(cx);
        let panel = cx.debug_bounds("palette-panel").expect("the address is asked for");
        let why = cx.debug_bounds("palette-why").expect("what for is said");
        assert!(why.left() >= panel.left() && why.right() <= panel.right(), "{why:?} in {panel:?}");
        assert!(why.bottom() <= panel.bottom() && why.size.height > px(40.), "several lines: {why:?} in {panel:?}");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert!(shell.read_with(cx, |s, _| s.palette.is_none() && s.toasts.is_empty()));
        assert!(!root.join(".git").exists());
    }
}

/// A command that would do nothing on what the page shows is not offered; from its keys, it says what it needs.
#[gpui::test]
fn the_palette_offers_what_works_on_the_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "palette-idle");
    fs::write(root.join("Table.csv"), "a,b\n1,2\n").unwrap();
    fs::write(root.join("Alpha.md"), "# Alpha\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    let offered = |cx: &mut gpui::VisualTestContext| {
        settle(cx);
        let (list, _) = shell.update_in(cx, |s, window, cx| s.palette_commands(window, cx));
        ["nav::CopyPath", "app::Outline"].map(|name| list.iter().any(|command| command.action == name))
    };
    assert_eq!(offered(cx), [false, true], "a new note has no file yet");
    cx.dispatch_action(nav::CopyPath);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Ouvrez d'abord un fichier")));
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Alpha.md"), window, cx));
    assert_eq!(offered(cx), [true, true]);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Table.csv"), window, cx));
    assert_eq!(offered(cx), [true, false]);
    // The path of the table, not that of a note under it.
    cx.dispatch_action(nav::CopyPath);
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some(root.join("Table.csv").display().to_string()));
    cx.dispatch_action(crate::actions::Outline);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Ouvrez d'abord une note")));
}
