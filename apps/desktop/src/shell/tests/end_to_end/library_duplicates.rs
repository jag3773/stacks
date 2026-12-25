//! Two notes of one source are found, compared and merged, with the links; cancelled first, then undone.

use super::super::library::{Cx, click, command, message, settings, until};
use super::*;

const KEEP: &str =
    "---\ncitekey: quist2020\ntitle: Quiet Harbours\ndoi: 10.5555/quiet\ntags: [mer]\n---\n# Notes\n\nÀ moi.\n";
const DROP: &str = "---\ncitekey: quistBis\ntitle: Quiet harbours, 2nd ed.\ndoi: https://doi.org/10.5555/QUIET\npublisher: Anvil\ntags: [port]\n---\nAutre passage.\n";
const LINKS: &str = "Voir [[bis]] et [[bis|le port]].\n";

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    fs::create_dir_all(root.join("References")).unwrap();
    let files = [("References/quist2020.md", KEEP), ("References/bis.md", DROP), ("Voyage.md", LINKS)];
    for (file, text) in files {
        fs::write(root.join(file), text).unwrap();
    }
    j.settle(cx);
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap_or_default();
    let as_before = || files.iter().all(|(file, text)| read(file) == *text);
    // Typed in a note that links to the one that goes, and not saved yet.
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Voyage.md"), window, cx));
    settle(cx);

    command("examiner les références en double", cx);
    until("the list", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("escape");
    until("the list again", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(as_before() && shell.read_with(cx, |s, _| s.dialog.is_none()));

    command("examiner les références en double", cx);
    until("the list", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Done, "fusionnée", cx);
    let merged = read("References/quist2020.md");
    for part in ["title: Quiet Harbours\n", "publisher: Anvil", "mer", "port", "À moi.", "Autre passage."] {
        assert!(merged.contains(part), "{part} in {merged}");
    }
    assert!(!root.join("References/bis.md").exists());
    assert_eq!(read("Voyage.md"), "Voir [[quist2020]] et [[quist2020|le port]].\n");
    assert_eq!(j.text(cx), read("Voyage.md"), "the open note is read again");
    until("no other", cx, |cx| cx.debug_bounds("duplicates-none").is_some());
    cx.simulate_keystrokes("escape");
    click("toast-undo", cx);
    message(shell, Tone::Done, "Annulé", cx);
    assert!(as_before(), "{}", read("Voyage.md"));

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    settle(cx);
    fs::remove_dir_all(root.join("References")).unwrap();
    fs::remove_file(root.join("Voyage.md")).unwrap();
    fs::remove_file(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    j.settle(cx);
}
