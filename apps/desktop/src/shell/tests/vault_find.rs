use super::*;
use gpui::{Bounds, Entity, Pixels};

type Cx = gpui::VisualTestContext;

fn state(shell: &Entity<Shell>, cx: &mut Cx) -> Option<(String, usize, usize, usize, usize)> {
    cx.run_until_parked();
    shell.read_with(cx, |s, cx| s.vault_state(cx))
}

fn keys_in(shell: &Entity<Shell>, cx: &mut Cx) -> &'static str {
    shell.update_in(cx, |s, window, cx| match s.vault_fields() {
        Some((query, _)) if query.focus_handle(cx).is_focused(window) => "query",
        Some((_, with)) if with.focus_handle(cx).is_focused(window) => "with",
        _ if s.pane().editor.focus_handle(cx).is_focused(window) => "note",
        _ => "elsewhere",
    })
}

fn inside(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.left() >= b.left() - px(0.5) && a.right() <= b.right() + px(0.5) && a.top() >= b.top() && a.bottom() <= b.bottom()
}

fn apart(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.right() <= b.left() || b.right() <= a.left() || a.bottom() <= b.top() || b.bottom() <= a.top()
}

fn click(cx: &mut Cx, name: &str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(leak(name.to_string())).unwrap_or_else(|| panic!("{name}")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn the_vault_search(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-find");
    fs::write(root.join("Alpha.md"), "# Alpha\n\na séance\ntwo séances\n").unwrap();
    fs::write(root.join("Beta.md"), "# Beta\n\nthe Séance\n").unwrap();
    fs::write(root.join("Gamma.md"), "# Gamma\n\nnone\n").unwrap();
    shell.update(cx, |s, cx| {
        s.rescan(cx);
        s.open_note(&root.join("Gamma.md"), cx);
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("séance");
    cx.simulate_keystrokes("secondary-shift-f");
    assert_eq!(shell.read_with(cx, |s, _| s.panel_view()), (nav::Mode::Search, nav::Panel::Split));
    assert_eq!(keys_in(&shell, cx), "query");
    assert_eq!(state(&shell, cx), Some(("séance".into(), 3, 2, 5, 0)));
    cx.simulate_keystrokes("down down enter");
    let open = shell.read_with(cx, |s, cx| (s.pane().path.clone(), s.pane().editor.read(cx).finding(cx)));
    assert_eq!(open, (Some(root.join("Alpha.md")), Some(("séance".into(), 2, 2))));
    assert_eq!(keys_in(&shell, cx), "note");
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("Séance");
    cx.simulate_keystrokes("alt-c");
    assert_eq!(state(&shell, cx), Some(("Séance".into(), 1, 1, 2, 0)));
    cx.simulate_keystrokes("alt-c");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2)), Some((3, 2)));
    cx.simulate_keystrokes("secondary-r");
    assert_eq!(keys_in(&shell, cx), "with");
    cx.simulate_input("concert");
    click(cx, "vault-dismiss-1");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2, s.3)), Some((2, 2, 4)));
    cx.simulate_keystrokes("secondary-enter");
    assert!(shell.read_with(cx, |s, _| s.palette.is_some()), "the count is shown first");
    assert_eq!(fs::read_to_string(root.join("Beta.md")).unwrap(), "# Beta\n\nthe Séance\n");
    cx.simulate_keystrokes("enter");
    assert_eq!(fs::read_to_string(root.join("Alpha.md")).unwrap(), "# Alpha\n\na séance\ntwo concerts\n");
    assert_eq!(fs::read_to_string(root.join("Beta.md")).unwrap(), "# Beta\n\nthe concert\n");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2)), Some((0, 0)));
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(root.join("Alpha.md")).unwrap(), "# Alpha\n\na séance\ntwo séances\n");
    assert_eq!(fs::read_to_string(root.join("Beta.md")).unwrap(), "# Beta\n\nthe Séance\n");
    assert_eq!(
        state(&shell, cx).map(|s| (s.1, s.2, s.3)),
        Some((2, 2, 4)),
        "the dismissed match stays aside after the undo"
    );
    click(cx, "vault-note-replace-2");
    assert_eq!(fs::read_to_string(root.join("Beta.md")).unwrap(), "# Beta\n\nthe concert\n");
    assert_eq!(fs::read_to_string(root.join("Alpha.md")).unwrap(), "# Alpha\n\na séance\ntwo séances\n");
    shell.update(cx, |s, cx| s.undo_swap(cx));
    cx.run_until_parked();
    let rows = |cx: &mut Cx| state(&shell, cx).unwrap().3;
    let before = rows(cx);
    click(cx, "vault-row-0");
    assert_eq!(rows(cx), before - 1);
    click(cx, "vault-row-0");
    assert_eq!(rows(cx), before);
    cx.simulate_keystrokes("secondary-shift-f escape");
    assert_eq!((keys_in(&shell, cx), shell.read_with(cx, |s, _| s.nav.mode())), ("note", nav::Mode::Search));
}

#[gpui::test]
fn the_vault_search_follows_the_notes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-find-changes");
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("word");
    assert_eq!(state(&shell, cx), Some(("word".into(), 0, 0, 0, 0)));
    fs::write(root.join("One.md"), "# One\n\na word\n").unwrap();
    fs::write(root.join("Two.md"), "# Two\n\na word, two words\n").unwrap();
    watch(cx);
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2)), Some((3, 2)));
    fs::remove_file(root.join("One.md")).unwrap();
    fs::rename(root.join("Two.md"), root.join("Three.md")).unwrap();
    watch(cx);
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2)), Some((2, 1)));
    fs::remove_file(root.join("Three.md")).unwrap();
    cx.simulate_keystrokes("down enter");
    assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "no longer there")));
    watch(cx);
    fs::write(root.join("Four.md"), "# Four\n\nword\n").unwrap();
    watch(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("(");
    cx.simulate_keystrokes("alt-r");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.3)), Some((0, 0)));
    cx.simulate_keystrokes("alt-r secondary-a");
    cx.simulate_input("not found");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.3)), Some((0, 0)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = root.join("Read only");
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("Five.md"), "# Five\n\nword\n").unwrap();
        watch(cx);
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o555)).unwrap();
        let readonly = fs::write(folder.join("probe"), "").is_err();
        cx.simulate_keystrokes("secondary-shift-f secondary-a");
        cx.simulate_input("word");
        cx.simulate_keystrokes("secondary-r");
        cx.simulate_input("noun");
        cx.simulate_keystrokes("secondary-enter");
        cx.simulate_keystrokes("enter");
        assert_eq!(fs::read_to_string(root.join("Four.md")).unwrap(), "# Four\n\nnoun\n");
        if readonly {
            assert_eq!(fs::read_to_string(folder.join("Five.md")).unwrap(), "# Five\n\nword\n");
            assert!(shell.read_with(cx, |s, _| s.told(Tone::Failed, "Five.md")));
        }
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[gpui::test]
fn the_vault_search_holds_its_place(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-find-measures");
    let long = format!("{} word {}", "naïve ".repeat(30), "x".repeat(200));
    for i in 0..12 {
        fs::write(
            root.join(format!("Note {i} with a name long enough to spill over.md")),
            format!("# N\n\n{long}\nword\n"),
        )
        .unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("word");
    cx.simulate_keystrokes("secondary-r");
    let zooms = [
        "secondary-0",
        "secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-= secondary-=",
    ];
    for zoom in zooms {
        cx.simulate_keystrokes(zoom);
        for list_w in [260., 600.] {
            shell.update(cx, |s, cx| {
                s.nav.set_list_w(px(list_w));
                cx.notify();
            });
            for width in [420., 860., 1600.] {
                cx.simulate_resize(size(px(width), px(1000.)));
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                let what = format!("zoom {zoom:.12}, panel {list_w}, {width} px");
                let panel = cx.debug_bounds("nav-panel").unwrap();
                let parts = [
                    "vault-chevron",
                    "vault-query",
                    "vault-case",
                    "vault-word",
                    "vault-regex",
                    "vault-with",
                    "vault-replace-all",
                    "vault-count",
                ]
                .map(|id| (id, cx.debug_bounds(id).unwrap()));
                for (i, (id, part)) in parts.iter().enumerate() {
                    assert!(inside(*part, panel), "{what}: {id} {part:?} in {panel:?}");
                    for (other, them) in &parts[i + 1..] {
                        assert!(apart(*part, *them), "{what}: {id} {part:?} over {other} {them:?}");
                    }
                }
                for row in 0..4 {
                    let row = cx.debug_bounds(leak(format!("vault-row-{row}"))).unwrap();
                    assert!(inside(row, panel) && row.top() >= parts[7].1.bottom(), "{what}: row {row:?} in {panel:?}");
                }
            }
        }
    }
}

#[gpui::test]
fn the_vault_search_of_5000_notes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-find-5000");
    for i in 0..5_000 {
        fs::write(
            root.join(format!("Note {i}.md")),
            format!("# Note {i}\n\nA text of a few words about café {i}.\nAnd another line.\n"),
        )
        .unwrap();
    }
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.run_until_parked();
    cx.simulate_keystrokes("secondary-shift-f");
    let query = shell.read_with(cx, |s, _| s.vault_fields().unwrap().0);
    query.update(cx, |field, cx| field.set("café 42", cx));
    shell.update(cx, |s, cx| s.vault_search(cx));
    let started = shell.read_with(cx, |s, cx| s.vault_state(cx)).map(|s| (s.1, s.2));
    assert_eq!(started, Some((0, 0)), "the keystroke waited for the results");
    assert_eq!(state(&shell, cx).map(|s| (s.1, s.2)), Some((111, 111)));
}

#[gpui::test]
fn the_word_found_is_not_cut(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "vault-find-cut");
    let lines = [
        "citekey: exampleNotebooksMemorySix2021".to_string(),
        "MWMWMWMWMWMWMWMWMWMWMWMWMWMWMWMWMWMW memory".to_string(),
        format!("{} memory", "漢字".repeat(30)),
        "a memory".to_string(),
    ];
    fs::write(root.join("Alpha.md"), format!("# A\n{}\n", lines.join("\n"))).unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    cx.simulate_resize(size(px(1360.), px(840.)));
    settle(cx);
    cx.simulate_keystrokes("secondary-shift-f");
    cx.simulate_input("memory");
    for _ in 0..10 {
        cx.executor().advance_clock(Duration::from_millis(300));
        settle(cx);
    }
    for (i, line) in lines.iter().enumerate() {
        let room = cx.debug_bounds(leak(format!("vault-text-{}", i + 1))).expect("a match").size.width;
        let (text, at, wide) = shell.update_in(cx, |s, window, _| s.vault_shown(i, window)).unwrap();
        assert_eq!(text[at.clone()].to_lowercase(), "memory");
        assert!(wide <= room, "{line}: {:?} is {wide:?} wide in {room:?}", &text[..at.end]);
        assert!(if i == 3 { text == *line } else { at.start > 4 }, "{text}");
    }
}
