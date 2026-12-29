//! The health page: what is wrong, a repair after a preview, and the report as a note, which never takes the place
//! of a note of the user.

use super::super::library::{Cx, click, command, message, settings, until};
use super::*;

const MINE: &str = "# Mine\n";

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    fs::create_dir_all(root.join("References/attachments")).unwrap();
    let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
    write("References/hopper1952.md", "---\ncitekey: hopper1952\ntitle: Education\npdf: \"[[hopper1952.pdf]]\"\n---\n");
    write("References/attachments/hopper1952.pdf", "%PDF");
    write("References/porter2011.md", "---\ncitekey: porter2011\ntitle: Value\nstatus: queued\n---\n");
    write("References/attachments/porter2011.epub", "epub");
    write("References/sans.md", "---\ntitle: Sans clé\n---\n");
    write("Stacks health check.md", MINE);
    j.settle(cx);
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap();

    command("vérifier la santé de la bibliothèque", cx);
    until("the check", cx, |cx| cx.debug_bounds("library-health-no-citekey").is_some());
    assert!(cx.debug_bounds("library-health-legacy").is_some());

    // The report as a note: the user's own is left alone, and the next one goes over the last.
    for _ in 0..2 {
        command("vérifier la santé de la bibliothèque", cx);
        until("the page", cx, |cx| cx.debug_bounds("library-health-save").is_some());
        click("library-health-save", cx);
        message(shell, Tone::Done, "Rapport écrit : Stacks health check 1", cx);
        shell.update(cx, |s, _| s.toasts.clear());
    }
    assert_eq!(read("Stacks health check.md"), MINE);
    assert!(read("Stacks health check 1.md").starts_with("---\nstacks: health-check\n"));
    assert!(!root.join("Stacks health check 2.md").exists());
    assert!(j.text(cx).contains("sans"), "it is open: {}", j.text(cx));

    // Nothing is written before the repairs are seen.
    let before = read("References/hopper1952.md");
    command("réparer les liens vers les pièces jointes", cx);
    until("the repairs", cx, |cx| cx.debug_bounds("choose-1").is_some());
    assert_eq!(read("References/hopper1952.md"), before);
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Done, "2 réparations faites", cx);
    let after = read("References/hopper1952.md");
    assert!(after.contains("attachments:") && !after.contains("\npdf:"), "{after}");
    assert!(read("References/porter2011.md").contains("porter2011.epub"));
    click("toast-undo", cx);
    message(shell, Tone::Done, "Annulé : 2 comme avant", cx);
    assert_eq!(read("References/hopper1952.md"), before);

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    settle(cx);
    fs::remove_dir_all(root.join("References")).unwrap();
    for file in ["Stacks health check.md", "Stacks health check 1.md", ::library::settings::SETTINGS_PATH] {
        fs::remove_file(root.join(file)).unwrap();
    }
    j.settle(cx);
}
