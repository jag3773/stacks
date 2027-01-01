//! With the automations off, nothing in the vault changes, whatever is dropped or saved in it.

use std::collections::BTreeMap;

use super::undo::hold;
use super::*;
use ::library::settings::SETTINGS_PATH;

/// Every file of the folder with its bytes, `.obsidian` and `.trash` included.
fn all(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { folders.push(path) } else { _ = out.insert(path.clone(), fs::read(path).unwrap()) }
        }
    }
    out
}

/// Everything that is done without being asked, asked for by the settings.
fn wants(root: &Path, on: bool) -> String {
    let tablet = serde_json::to_string(root.join("Tablette").to_str().unwrap()).unwrap();
    format!(
        r#"{{"app": {{"automations": {on}}}, "tabletFolder": {tablet}, "sendStatus": "reading", "extractOnPdfSave": true,
        "processInboxAutomatically": true, "completeOnIdentifier": true, "autoExport": true, "exportPath": "biblio.json"}}"#
    )
}

fn source(status: &str) -> String {
    format!("---\ncitekey: a\ntitle: A\nstatus: {status}\nattachments: [\"[[a.pdf]]\"]\n---\nMoi.\n")
}

#[gpui::test]
fn off_means_that_nothing_changes(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "unasked");
    let vault = root.join("Coffre");
    write(&vault, ".obsidian/app.json", "{}");
    write(&vault, "References/a.md", &source("queued"));
    write(&vault, "References/attachments/a.pdf", "x");
    fs::write(vault.join("References/attachments/a.pdf"), paper(false)).unwrap();
    write(&vault, "Tablette/a.pdf", "x");
    fs::write(vault.join("Tablette/a.pdf"), paper(true)).unwrap();
    write(&vault, SETTINGS_PATH, &wants(&vault, false));
    shell.update_in(cx, |s, window, cx| s.set_vault(vault.clone(), window, cx));
    settle(cx);
    let server = crossref();
    ask(&shell, &server, cx);
    pass(1000, cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
    // Of everything, in the inbox and elsewhere.
    write(&vault, "Inbox/clip.md", "---\nurl: https://quiet.example/page\ndoi: 10.5555/quiet\n---\nLu.\n");
    write(&vault, "Inbox/livre.epub", "pas un livre");
    write(&vault, "Inbox/article.pdf", "x");
    fs::write(vault.join("Inbox/article.pdf"), paper(true)).unwrap();
    write(&vault, "Inbox/9780141439518.txt", "9780141439518");
    write(&vault, "References/b.md", "---\ndoi: 10.5555/quiet\n---\n");
    write(&vault, "References/a.md", &source("reading"));
    fs::write(vault.join("References/attachments/a.pdf"), paper(true)).unwrap();
    let before = all(&vault);
    for _ in 0..40 {
        pass(5000, cx);
    }
    let after = all(&vault);
    let changed: Vec<_> = after.keys().chain(before.keys()).filter(|p| before.get(*p) != after.get(*p)).collect();
    assert!(changed.is_empty(), "{changed:?}");
    assert!(server.asked().is_empty(), "{:?}", server.asked());
}

/// What waits behind a long job of the user is not done once the automations are off.
#[gpui::test]
fn what_waits_its_turn_stops_with_the_setting(cx: &mut TestAppContext) {
    if !made::pdfium() {
        return;
    }
    let (root, shell, cx, _config) = start(cx, "unasked-waits");
    write(&root, "References/a.md", &source("queued"));
    write(&root, "References/attachments/a.pdf", "x");
    fs::write(root.join("References/attachments/a.pdf"), paper(false)).unwrap();
    let on = r#"{"app": {"automations": true}, "extractOnPdfSave": true}"#;
    settings(&root, on, cx);
    ask(&shell, &server::empty(), cx);
    pass(1000, cx);
    // What the first PDF asked for is over: it would read the second.
    until("quiet", cx, |cx| shell.read_with(cx, |s, _| !s.library.auto.busy));
    let held = hold(&shell, cx);
    fs::write(root.join("References/attachments/a.pdf"), paper(true)).unwrap();
    for _ in 0..5 {
        pass(1000, cx);
    }
    // The switch of the page turns them off, in the file too: it may be read again before the work that waits.
    write(&root, ".stacks/library.json", r#"{"app": {"automations": false}, "extractOnPdfSave": true}"#);
    shell.update(cx, |s, _| {
        let library = &s.library.shelf.as_ref().unwrap().library;
        let mut settings = ::library::settings::Settings::clone(&library.settings());
        settings.app.automations = false;
        library.set_settings(settings);
    });
    held.send(()).unwrap();
    for _ in 0..5 {
        pass(1000, cx);
    }
    assert_eq!(fs::read_to_string(root.join("References/a.md")).unwrap(), source("queued"));
}
