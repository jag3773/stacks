//! The welcome page, with no vault open, shows the messages as the panes do.

use super::*;

/// A window without a vault, and a folder for the clones, which stays until the test ends.
fn welcome<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TempDir, Entity<Shell>, &'a mut gpui::VisualTestContext, platform::config::Isolated) {
    let root = TempDir::new(name);
    let config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(None, Vec::new(), window, cx));
    cx.run_until_parked();
    (root, shell, cx, config)
}

/// The tone, the text and the place on the page of the last message; it is wholly in the window.
fn seen(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> (Tone, String, Bounds<Pixels>) {
    let (id, tone, text) =
        shell.read_with(cx, |s, _| s.toasts.last().map(|t| (t.id, t.tone, t.text.clone()))).expect("a message");
    let card = cx.debug_bounds(leak(format!("toast-card-{id}"))).unwrap_or_else(|| panic!("not drawn: {text}"));
    let window = cx.update(|window, _| window.viewport_size());
    assert!(card.left() >= px(0.) && card.right() <= window.width, "{card:?} in {window:?}");
    assert!(card.top() >= px(0.) && card.bottom() <= window.height, "{card:?} in {window:?}");
    (tone, text, card)
}

/// The folder exists already, a clone is under way, then it fails: each is said where the button was pressed.
#[gpui::test]
fn a_clone_from_the_welcome_page_says_what_happens(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = welcome(cx, "welcome-clone");
    // An address that leads to no repository, on this computer: git answers without a network.
    let url = root.join("nulle-part/notes.git").display().to_string();
    fs::create_dir(root.join("notes")).unwrap();
    for width in [360., 860.] {
        cx.simulate_resize(size(px(width), px(640.)));
        shell.update_in(cx, |s, window, cx| s.clone_to(url.clone(), root.to_path_buf(), window, cx));
        cx.run_until_parked();
        let (tone, text, card) = seen(&shell, cx);
        assert_eq!(tone, Tone::Failed);
        assert!(text.contains("ce dossier existe déjà"), "{text}");
        // A click takes it away, as over the panes.
        cx.simulate_click(card.center(), gpui::Modifiers::none());
        assert!(shell.read_with(cx, |s, _| s.toasts.is_empty()));
    }
    fs::remove_dir(root.join("notes")).unwrap();
    shell.update_in(cx, |s, window, cx| s.clone_to(url.clone(), root.to_path_buf(), window, cx));
    // Drawn before git is given its turn.
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let (tone, text, _) = seen(&shell, cx);
    assert_eq!((tone, text.as_str()), (Tone::Busy, "Clonage du coffre…"));
    cx.run_until_parked();
    let (tone, text, _) = seen(&shell, cx);
    assert_eq!(tone, Tone::Failed);
    assert!(text.starts_with("Clonage impossible"), "{text}");
    assert_eq!(shell.read_with(cx, |s, _| s.toasts.len()), 1, "the clone is no longer under way");
}

/// A vault folder that cannot be made: its place is under a file.
#[gpui::test]
fn a_vault_that_cannot_be_made_is_said_on_the_welcome_page(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = welcome(cx, "welcome-create");
    fs::write(root.join("fichier"), "").unwrap();
    let place = root.join("fichier/Notes");
    shell.update_in(cx, |s, window, cx| s.create_vault(place, window, cx));
    cx.run_until_parked();
    let (tone, text, _) = seen(&shell, cx);
    assert_eq!(tone, Tone::Failed);
    assert!(text.starts_with("Impossible de créer le coffre"), "{text}");
}
