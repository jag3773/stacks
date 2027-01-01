use super::super::library::{Cx, click, command, message, settings, until};
use super::*;

const KEEP: &str =
    "---\ncitekey: quist2020\ntitle: Quiet Harbours\ndoi: 10.5555/quiet\ntags: [sea]\n---\n# Notes\n\nMine.\n";
const DROP: &str = "---\ncitekey: quistTwo\ntitle: Quiet harbours, 2nd ed.\ndoi: https://doi.org/10.5555/QUIET\npublisher: Anvil\ntags: [port]\n---\nAnother passage.\n";
const LINKS: &str = "See [[two]] and [[two|the port]].\n";

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    fs::create_dir_all(root.join("References")).unwrap();
    let files = [("References/quist2020.md", KEEP), ("References/two.md", DROP), ("Travel.md", LINKS)];
    for (file, text) in files {
        fs::write(root.join(file), text).unwrap();
    }
    j.settle(cx);
    let read = |file: &str| fs::read_to_string(root.join(file)).unwrap_or_default();
    let as_before = || files.iter().all(|(file, text)| read(file) == *text);
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Travel.md"), window, cx));
    settle(cx);

    command("review duplicate references", cx);
    until("the list", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("escape");
    until("the list again", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(as_before() && shell.read_with(cx, |s, _| s.dialog.is_none()));

    command("review duplicate references", cx);
    until("the list", cx, |cx| cx.debug_bounds("duplicates-0").is_some());
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("merge-table").is_some());
    cx.simulate_keystrokes("enter");
    message(shell, Tone::Done, "Merged", cx);
    let merged = read("References/quist2020.md");
    for part in ["title: Quiet Harbours\n", "publisher: Anvil", "sea", "port", "Mine.", "Another passage."] {
        assert!(merged.contains(part), "{part} in {merged}");
    }
    assert!(!root.join("References/two.md").exists());
    assert_eq!(read("Travel.md"), "See [[quist2020]] and [[quist2020|the port]].\n");
    assert_eq!(j.text(cx), read("Travel.md"), "the open note is read again");
    until("no other, so no list", cx, |cx| shell.read_with(cx, |s, _| s.dialog.is_none()));
    click("toast-undo", cx);
    message(shell, Tone::Done, "Undone", cx);
    assert!(as_before(), "{}", read("Travel.md"));

    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    settle(cx);
    fs::remove_dir_all(root.join("References")).unwrap();
    fs::remove_file(root.join("Travel.md")).unwrap();
    fs::remove_file(root.join(::library::settings::SETTINGS_PATH)).unwrap();
    j.settle(cx);
}
