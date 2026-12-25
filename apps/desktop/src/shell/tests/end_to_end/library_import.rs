//! A bibliography file is previewed, imported while a note is being written, and the import is undone.

use super::super::library::{Cx, settings, until};
use super::*;
use crate::views::library::import::Import;

const NOTE: &str = "References/quist2020.md";

pub(super) fn run(j: &Journey, cx: &mut Cx) {
    let Journey { shell, root } = j;
    settings(root, "{}", cx);
    fs::write(
        root.join("refs.ris"),
        "TY  - BOOK\nID  - quist2020\nTI  - Quiet Harbours\nPB  - Anvil\nPY  - 2020\nER  - \n\
         TY  - BOOK\nID  - ong1982\nTI  - Orality\nAU  - Ong, Walter\nPY  - 1982\nER  - \n",
    )
    .unwrap();
    j.settle(cx);
    // Typed in a note that the import completes, and not saved yet.
    shell.update_in(cx, |s, window, cx| s.open(&root.join(NOTE), window, cx));
    settle(cx);
    cx.simulate_keystrokes("secondary-end");
    cx.simulate_input("À relire.");

    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input(">importer un fichier de bibliographie");
    cx.simulate_keystrokes("enter");
    until("the dialog", cx, |cx| shell.read_with(cx, |s, _| s.dialog_of::<Import>().is_some()));
    cx.simulate_input("refs.ris");
    cx.simulate_keystrokes("enter");
    until("the preview", cx, |cx| cx.debug_bounds("import-preview").is_some());
    let before = fs::read_to_string(root.join(NOTE)).unwrap();
    assert!(before.ends_with("À relire."), "read as typed: {before}");
    assert!(!before.contains("Anvil") && !root.join("References/ong1982.md").exists());
    cx.simulate_keystrokes("enter");
    until("the import", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "1 note complétée, 1 créée")));
    settle(cx);
    assert!(j.text(cx).contains("# RIS import"), "its report is open: {}", j.text(cx));
    let after = fs::read_to_string(root.join(NOTE)).unwrap();
    assert!(after.contains("Anvil") && after.ends_with("À relire."), "{after}");
    let report = shell.read_with(cx, |s, _| s.pane().path.clone()).unwrap();

    // The message gives the way back.
    cx.simulate_keystrokes("secondary-p");
    cx.simulate_input(">annuler le dernier import");
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("enter");
    until("the way back", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Done, "Import annulé")));
    assert_eq!(fs::read_to_string(root.join(NOTE)).unwrap(), before);
    assert!(!root.join("References/ong1982.md").exists());

    // The vault as it was for the next chapters.
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    fs::remove_dir_all(root.join("References")).unwrap();
    for file in ["refs.ris", "Brouillon.md", ::library::settings::SETTINGS_PATH] {
        fs::remove_file(root.join(file)).unwrap();
    }
    fs::remove_file(report).ok();
    j.settle(cx);
}
