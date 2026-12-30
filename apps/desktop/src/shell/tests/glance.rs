//! The preview of a link: by the pointer, by its command, and what takes it away.

use super::*;
use crate::actions::PreviewLink;

fn setup<'a>(
    cx: &'a mut TestAppContext,
    name: &str,
) -> (TempDir, Entity<Shell>, &'a mut gpui::VisualTestContext, platform::config::Isolated) {
    let (root, shell, cx, config) = start(cx, name);
    fs::create_dir(root.join("A")).unwrap();
    fs::write(root.join("A/Cible.md"), "---\nx: 1\n---\n# Cible\n\nPremière ligne.\n\n## Partie\n\nSuite.\n").unwrap();
    fs::write(root.join("Note.md"), "# Note\n\n[[Cible]]\n\n[[Cible#Partie]]\n\n[[Absente]]\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Note.md"), window, cx));
    settle(cx);
    (root, shell, cx, config)
}

/// The title of the card and its text.
fn card(shell: &Entity<Shell>, cx: &mut gpui::VisualTestContext) -> Option<(String, Option<String>)> {
    settle(cx);
    shell.read_with(cx, |s, cx| {
        let card = s.glance.card.as_ref()?;
        Some((card.title.clone(), card.text.as_ref().map(|text| text.read(cx).text().to_string())))
    })
}

/// The window point of `what` in the note.
fn on(shell: &Entity<Shell>, what: &str, cx: &mut gpui::VisualTestContext) -> Point<Pixels> {
    settle(cx);
    shell.read_with(cx, |s, cx| {
        let editor = s.pane().editor.read(cx);
        editor.point_of(editor.text().find(what).unwrap() + 4).unwrap()
    })
}

fn wait(cx: &mut gpui::VisualTestContext, ms: u64) {
    cx.executor().advance_clock(Duration::from_millis(ms));
    settle(cx);
}

#[gpui::test]
fn the_pointer_resting_on_a_link_shows_its_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = setup(cx, "glance");
    let none = gpui::Modifiers::none();
    let link = on(&shell, "[[Cible]]", cx);
    cx.simulate_mouse_move(link, None, none);
    wait(cx, 100);
    assert_eq!(card(&shell, cx), None, "not at once");
    wait(cx, 300);
    let shown = "# Cible\n\nPremière ligne.\n\n## Partie\n\nSuite.";
    assert_eq!(card(&shell, cx), Some(("Cible".into(), Some(shown.into()))));

    // The card is under the link; the pointer goes into it without losing it, and a click opens the note.
    let area = cx.debug_bounds("glance").unwrap();
    assert!(area.top() > link.y && area.size.height > px(100.), "{area:?}");
    // The gesture that opens a link is not one to guess: the card tells it, inside its frame.
    let how = cx.debug_bounds("glance-how").expect("how to open the link");
    assert!(area.contains(&how.origin) && area.contains(&how.bottom_right()), "{how:?} in {area:?}");
    cx.simulate_mouse_move(area.center(), None, none);
    wait(cx, 1000);
    assert!(card(&shell, cx).is_some());
    cx.simulate_click(area.center(), none);
    settle(cx);
    assert!(card(&shell, cx).is_none());
    assert_eq!(shell.read_with(cx, |s, _| s.pane().path.clone()), Some(root.join("A/Cible.md")));
}

#[gpui::test]
fn the_card_goes_with_the_pointer_and_a_link_only_crossed_shows_nothing(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = setup(cx, "glance-away");
    let none = gpui::Modifiers::none();
    let (link, title) = (on(&shell, "[[Cible#", cx), on(&shell, "# Note", cx));
    cx.simulate_mouse_move(link, None, none);
    wait(cx, 100);
    cx.simulate_mouse_move(title, None, none);
    wait(cx, 1000);
    assert_eq!(card(&shell, cx), None);

    cx.simulate_mouse_move(link, None, none);
    wait(cx, 400);
    assert_eq!(card(&shell, cx), Some(("Cible".into(), Some("## Partie\n\nSuite.".into()))));
    cx.simulate_mouse_move(title, None, none);
    wait(cx, 400);
    assert_eq!(card(&shell, cx), None);

    // Out of the note in one move, onto the side panel: the note is told nothing, the window sees it.
    cx.simulate_mouse_move(link, None, none);
    wait(cx, 400);
    assert!(card(&shell, cx).is_some());
    let panel = cx.debug_bounds("nav-search").unwrap().center();
    cx.simulate_mouse_move(panel, None, none);
    wait(cx, 400);
    assert_eq!(card(&shell, cx), None);
}

#[gpui::test]
fn the_command_previews_the_link_under_the_cursor(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = setup(cx, "glance-keys");
    let at = |what: &str, cx: &mut gpui::VisualTestContext| {
        shell.update(cx, |s, cx| {
            let editor = s.pane().editor.clone();
            editor.update(cx, |e, cx| e.jump(e.text().find(what).unwrap() + 3, false, cx));
        });
        settle(cx);
        cx.simulate_keystrokes("secondary-shift-i");
        card(&shell, cx)
    };
    assert_eq!(at("[[Cible#", cx), Some(("Cible".into(), Some("## Partie\n\nSuite.".into()))));
    // Any key takes it away, the same one too; the note is as it was.
    cx.simulate_keystrokes("escape");
    assert_eq!(card(&shell, cx), None);
    assert!(at("[[Cible]]", cx).is_some());
    cx.dispatch_action(PreviewLink);
    assert_eq!(card(&shell, cx), None);
    assert_eq!(at("[[Absente]]", cx), Some(("Absente".into(), None)), "said not to exist yet, and not created");
    cx.simulate_keystrokes("escape");
    assert_eq!(at("# Note", cx), None);
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Info, "Placez le curseur sur un lien")));
    assert!(!root.join("Absente.md").exists());
}

/// The first lines of a note, from the key to the frame that shows them, in a vault of 21,000 notes: 100 ms at most
/// is what the plan asks, in a release build.
#[gpui::test]
#[ignore]
fn glance_scale(cx: &mut TestAppContext) {
    use super::benches::{GESTURE, synthetic_vault, within};
    let (root, shell, cx, _config) = start(cx, "glance-scale");
    synthetic_vault(&root, 21_000);
    shell.update(cx, |s, cx| s.rescan(cx));
    settle(cx);
    shell.update(cx, |s, cx| s.open_note(&root.join("d1/Note 1.md"), cx));
    settle(cx);
    for i in 0..5 {
        shell.update(cx, |s, cx| {
            s.pane()
                .editor
                .clone()
                .update(cx, |e, cx| e.jump(e.text().match_indices("[[").nth(i).unwrap().0 + 3, false, cx))
        });
        settle(cx);
        let began = std::time::Instant::now();
        cx.dispatch_action(PreviewLink);
        cx.run_until_parked();
        assert!(shell.read_with(cx, |s, _| s.glance.card.as_ref().is_some_and(|card| card.text.is_some())));
        within("preview of a link", began.elapsed(), GESTURE);
        shell.update(cx, |s, cx| s.close_glance(cx));
    }
}
