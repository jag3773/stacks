//! What the network answers is somebody else's: long, wrong, endless, or made to write elsewhere.

use super::*;
use crate::views::library::{add::Add, choose::Choose, dialog::Step};

/// The files of the vault, without the app's own.
fn made(root: &Path) -> impl Iterator<Item = PathBuf> {
    files(root).into_iter().filter(|file| !file.to_string_lossy().contains("/.config/"))
}

fn look_up(shell: &Entity<Shell>, typed: &str, cx: &mut Cx) -> Entity<Add> {
    shell.update_in(cx, |s, window, cx| s.add_source(window, cx));
    settle(cx);
    let add = shell.read_with(cx, |s, _| s.dialog_of::<Add>()).unwrap();
    cx.simulate_input(typed);
    cx.simulate_keystrokes("enter");
    until("an answer", cx, |cx| add.read_with(cx, |add, _| !matches!(add.step, Step::Loading(_))));
    add
}

/// Markup, line ends, slashes and links in a title or a name stay text, and the note stays in its folder.
#[gpui::test]
fn a_hostile_record_stays_in_its_note(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "hostile-record");
    let title = "../../<b>Évadé</b>\\n---\\ninjected: true\\n[[Climat]] `x` \\u202e ../x/";
    let long = "z".repeat(200_000);
    let record = format!(
        r#"{{"message": {{"type": "journal-article", "title": ["{title}"], "DOI": "10.5555/quiet",
        "author": [{{"given": "../..", "family": "/etc/[[x]]\n: y"}}], "issued": {{"date-parts": [[2020]]}},
        "container-title": ["{long}"], "publisher": "a: b # c\n- d"}}}}"#
    )
    .replace("\n: y", "\\n: y")
    .replace("\n- d", "\\n- d");
    let server = server::serve(move |path| match path.starts_with("api.crossref.org") {
        true => server::json(&record),
        false => server::not_found(),
    });
    ask(&shell, &server, cx);
    let outside: Vec<_> = made(&root).collect();
    let add = look_up(&shell, "10.5555/quiet", cx);
    assert!(cx.debug_bounds("add-found").is_some(), "{:?}", add.read_with(cx, |add, _| add.step.clone()));
    let button = cx.debug_bounds("dialog-confirm").expect("the button is in sight");
    assert!(button.bottom() < cx.update(|window, _| window.viewport_size().height));
    drop(add);
    cx.simulate_keystrokes("enter");
    message(&shell, Tone::Done, "Ajoutée", cx);
    let made: Vec<_> = made(&root).filter(|file| !outside.contains(file)).collect();
    assert_eq!(made.len(), 1, "{made:?}");
    assert_eq!(made[0].parent(), Some(root.join("References").as_path()));
    let text = fs::read_to_string(&made[0]).unwrap();
    assert!(!text.lines().any(|line| line.starts_with("injected") || line.starts_with("- d")), "{text:.600}");
}

/// A service that never answers, or answers nonsense: the window stays live, Escape leaves, an error is a sentence.
#[gpui::test]
fn a_service_that_fails_lets_go(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "hostile-service");
    let server = server::serve(|path| {
        if path.to_lowercase().contains("slow") {
            return None;
        }
        Some((200, "application/json", "[[[[[{\"message\": 12".repeat(2000)))
    });
    ask(&shell, &server, cx);
    let add = look_up(&shell, "10.5555/quiet", cx);
    assert!(add.read_with(cx, |add, _| matches!(&add.step, Step::Failed(why) if why.len() < 600)));
    drop(add);
    cx.simulate_keystrokes("escape");
    shell.update_in(cx, |s, window, cx| s.add_source(window, cx));
    settle(cx);
    cx.simulate_input("10.5555/slow");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none()));
    cx.simulate_input("encore là");
    assert!(shell.read_with(cx, |s, cx| s.pane().editor.read(cx).text().contains("encore là")));
    assert!(!root.join("References").exists());
}

/// An address of this computer or its network in a note or a clip is asked for by nobody, by itself or on request.
#[gpui::test]
fn a_local_address_is_not_asked_for(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "hostile-local");
    let server = server::serve(|_| Some((200, "text/html", "<title>Routeur</title>".into())));
    settings(&root, r#"{"app": {"automations": true}}"#, cx);
    ask(&shell, &server, cx);
    pass(1000, cx);
    write(&root, "Inbox/clip.md", "---\nurl: http://192.168.1.1/admin?reset=1\n---\nLu.\n");
    write(&root, "References/a.md", "---\ncitekey: a\ntitle: A\nurl: http://localhost:8080/stop\n---\n");
    write(&root, "References/b.md", "---\nurl: http://127.0.0.1/stop\n---\n");
    for _ in 0..10 {
        pass(5000, cx);
    }
    shell.update_in(cx, |s, window, cx| {
        s.refresh_note(store::VaultPath::new("References/a.md").unwrap(), window, cx);
    });
    let view = shell.read_with(cx, |s, _| s.dialog_of::<Choose>()).unwrap();
    until("an answer", cx, |cx| view.read_with(cx, |view, _| !matches!(view.step, Step::Loading(_))));
    let near: Vec<_> = server.asked().into_iter().filter(|p| p.contains("192.168") || p.contains("/stop")).collect();
    assert!(near.is_empty(), "{near:?}");
}
