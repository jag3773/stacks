//! A PDF goes to the tablet by a status, comes back with its highlights, and asks when both copies changed.

use super::super::library::{Cx, ask, by_itself, click, made, paper, press_button, server, settings, until, write};
use super::*;
use crate::views::library::conflict::Conflict;

const NOTE: &str = "References/quiet.md";
const PDF: &str = "References/attachments/quiet.pdf";

/// The article, saved once more by some reader.
fn saved(marked: bool, by: &str) -> Vec<u8> {
    let mut pdf = paper(marked);
    pdf.extend(format!("\n% {by}\n").bytes());
    pdf
}

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    if !made::pdfium() {
        return;
    }
    let tablet = TempDir::new("tablet");
    let folder = serde_json::to_string(tablet.to_str().unwrap()).unwrap();
    let before = r#""app": {"automations": true}"#;
    let set = |more: &str| format!(r#"{{{before}, "sendStatus": "reading", "returnStatus": "reviewing"{more}}}"#);
    let note =
        |status: &str| format!("---\ncitekey: quiet\nstatus: {status}\nattachments: [\"[[quiet.pdf]]\"]\n---\nMoi.\n");
    let text = || fs::read_to_string(root.join(NOTE)).unwrap();
    let sent = tablet.join("quiet.pdf");
    write(root, NOTE, &note("queued"));
    fs::create_dir_all(root.join("References/attachments")).unwrap();
    fs::write(root.join(PDF), paper(false)).unwrap();
    settings(root, &set(&format!(r#", "tabletFolder": {folder}"#)), cx);
    ask(shell, &server::empty(), cx);
    for _ in 0..5 {
        j.settle(cx);
    }
    assert!(!sent.exists(), "nothing goes there before its status says so");

    // The status sends it.
    write(root, NOTE, &note("reading"));
    by_itself("sent", cx, |_| sent.exists());
    assert_eq!(fs::read(&sent).unwrap(), paper(false));
    until("known", cx, |cx| {
        shell.read_with(cx, |s, _| !s.library.shelf.as_ref().unwrap().library.settings().tablet_sent.is_empty())
    });

    // The tablet's reader saves it: it comes back, with its highlights and the status of the setting.
    fs::write(&sent, paper(true)).unwrap();
    by_itself("back", cx, |_| text().contains("quick brown"));
    by_itself("its status", cx, |_| text().contains("status: reviewing"));
    assert!(text().contains("Moi.\n") && fs::read(root.join(PDF)).unwrap() == paper(true));
    // Looked at from the commands: what came back.
    shell.update_in(cx, |s, window, cx| s.show_tablet(window, cx));
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);

    // Both copies change. By itself the app only says so, and touches neither.
    let folder = root.join("References/attachments");
    let copies = || fs::read_dir(&folder).unwrap().count();
    let (ours, theirs) = (saved(true, "vault"), saved(true, "tablet"));
    fs::write(root.join(PDF), &ours).unwrap();
    fs::write(&sent, &theirs).unwrap();
    by_itself("told", cx, |cx| cx.debug_bounds("toast-offer").is_some());
    assert!(fs::read(root.join(PDF)).unwrap() == ours && fs::read(&sent).unwrap() == theirs && copies() == 1);
    let asked = |cx: &mut Cx| shell.read_with(cx, |s, _| s.dialog_of::<Conflict>().is_some());
    let idle = |cx: &mut Cx| shell.read_with(cx, |s, _| s.dialog.is_none() && !s.library_may_rename());
    click("toast-offer", cx);
    until("the question", cx, asked);
    // Enter chooses nothing; Escape leaves both.
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(asked(cx));
    cx.simulate_keystrokes("escape");
    until("left", cx, idle);
    assert!(fs::read(root.join(PDF)).unwrap() == ours && fs::read(&sent).unwrap() == theirs && copies() == 1);

    // The vault's copy is kept, the tablet's is beside it.
    shell.update_in(cx, |s, window, cx| s.check_tablet(window, cx));
    until("the question again", cx, asked);
    // By the keys: the second button.
    press_button(2, cx);
    until("kept", cx, idle);
    assert!(fs::read(root.join(PDF)).unwrap() == ours && copies() == 2);

    // The tablet's copy is taken, the vault's is beside it.
    let (ours, theirs) = (saved(true, "vault again"), saved(true, "tablet again"));
    // At once: the check asked for comes before the app sees them by itself.
    fs::write(root.join(PDF), &ours).unwrap();
    fs::write(&sent, &theirs).unwrap();
    shell.update_in(cx, |s, window, cx| s.check_tablet(window, cx));
    until("the last question", cx, asked);
    click("conflict-take", cx);
    until("taken", cx, idle);
    assert!(fs::read(root.join(PDF)).unwrap() == theirs && copies() == 3);

    // Renamed here, the PDF still goes with its copy.
    let renamed = root.join("References/attachments/calme.pdf");
    fs::rename(root.join(PDF), &renamed).unwrap();
    shell.update(cx, |s, cx| s.relocate(&root.join(PDF), &renamed, false, cx));
    until("the record follows", cx, |cx| {
        let shelf = shell.read_with(cx, |s, _| s.library.shelf.clone().unwrap());
        shelf.library.settings().tablet_sent.values().any(|sent| sent.attachment.ends_with("calme.pdf"))
    });

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    fs::remove_dir_all(root.join("References")).unwrap();
    fs::remove_file(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    j.settle(cx);
}
