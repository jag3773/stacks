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
