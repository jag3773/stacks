//! The icons of the vault, when a sync or an agent wrote them while the window was open.

use super::*;

fn window<'a>(
    cx: &'a mut TestAppContext,
    tag: &str,
    text: &str,
) -> (TempDir, Entity<Shell>, &'a mut gpui::VisualTestContext, platform::config::Isolated) {
    let root = TempDir::new(tag);
    let config = isolated_config(&root);
    cx.update(bind_keys);
    cx.update(init_fonts);
    fs::write(root.join("Note.md"), text).unwrap();
    let note = root.join("Note.md");
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(Some(root.clone()), vec![note], window, cx));
    cx.run_until_parked();
    (root, shell, cx, config)
}

/// An icon chosen here keeps those another computer chose, brought by a sync since the vault opened.
#[gpui::test]
fn icons_that_came_since_the_opening_are_kept(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = window(cx, "icons-outside", "# Note\n");
    fs::write(root.join("Other.md"), "# Other\n").unwrap();
    fs::write(root.join(".stacks-icons"), "heart\tOther.md\n").unwrap();
    watch(cx);
    // What `git_sync` does after a merge.
    shell.update(cx, |s, cx| {
        s.reread_panes(cx);
        s.rescan(cx);
    });
    watch(cx);
    let shown = shell.read_with(cx, |s, _| s.icons.get(&root.join("Other.md")).cloned());
    assert_eq!(shown.as_deref(), Some("heart"), "shown without opening the vault again");
    shell.update(cx, |s, cx| s.set_icon(root.join("Note.md"), Some("star"), cx));
    let icons = fs::read_to_string(root.join(".stacks-icons")).unwrap();
    assert!(icons.contains("heart\tOther.md") && icons.contains("star\tNote.md"), "{icons:?}");
}
