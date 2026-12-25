//! Another program changes the library's settings: the page shows them, and a broken file changes nothing.

use ::library::settings::{SETTINGS_PATH, Settings};

use super::super::library::{click, set, until, write};
use super::*;

pub(super) fn run(j: &Journey, cx: &mut gpui::VisualTestContext) {
    let Journey { shell, root } = j;
    let file = root.join(SETTINGS_PATH);
    cx.update(|window, cx| window.dispatch_action(Box::new(LibrarySettings), cx));
    settle(cx);
    let value = |key: &str, cx: &mut gpui::VisualTestContext| {
        shell.read_with(cx, |s, _| s.library_value(library_settings::LibraryRow::named(key).unwrap()).unwrap())
    };
    assert!(cx.debug_bounds("settings-row-automations").is_some(), "the page is on the library");
    assert!(!file.exists(), "opening the page writes nothing");

    // Changed here: written there, and nothing else is lost.
    click("settings-automations-switch", cx);
    until("the setting is written", cx, |_| file.exists());
    let read = |file: &Path| Settings::from_json(&fs::read_to_string(file).unwrap()).unwrap();
    assert!(!read(&file).app.automations);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));

    // Changed there while a text is typed here: the other rows follow, this one keeps what is typed.
    click("settings-references-folder-value", cx);
    cx.simulate_input("Sources");
    let other = Settings { inbox_folder: "Arrivées".into(), references_folder: "Biblio".into(), ..read(&file) };
    write(root, SETTINGS_PATH, &other.to_json().unwrap());
    j.settle(cx);
    assert_eq!(value("inbox-folder", cx), "Arrivées");
    assert_eq!(value("references-folder", cx), "Biblio");
    assert!(cx.debug_bounds("settings-edit").is_some());
    cx.simulate_keystrokes("enter");
    until("the text is saved", cx, |_| read(&file).references_folder == "Sources");
    assert_eq!(read(&file).inbox_folder, "Arrivées");

    // Refused: the row says why and stays open; Escape puts the value back.
    click("settings-references-folder-value", cx);
    cx.simulate_keystrokes("backspace enter");
    settle(cx);
    assert!(cx.debug_bounds("settings-refused").is_some());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("settings-edit").is_none());
    assert_eq!(value("references-folder", cx), "Sources");

    // Half written by a sync: said on the page, the settings in use stay, and nothing is written over it.
    write(root, SETTINGS_PATH, "{\"referencesFolder\": \"Au");
    j.settle(cx);
    assert!(cx.debug_bounds("settings-library-state").is_some());
    assert_eq!(set(shell, cx).references_folder, "Sources");
    click("settings-automations-switch", cx);
    until("the refusal", cx, |cx| shell.read_with(cx, |s, _| s.told(Tone::Failed, "n'a pas été changé")));
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"referencesFolder\": \"Au");
    assert_eq!(value("automations", cx), "off");

    // Mended: as before the page was opened, for the next chapters.
    write(root, SETTINGS_PATH, &Settings::default().to_json().unwrap());
    j.settle(cx);
    assert!(cx.debug_bounds("settings-library-state").is_none());
    assert_eq!(value("references-folder", cx), "References");
    shell.update_in(cx, |s, window, cx| s.settings_escape(window, cx));
    shell.update_in(cx, |s, window, cx| s.open(&root.join("Courses.md"), window, cx));
    // The tree of the next chapters is as it was.
    fs::remove_dir_all(root.join("References")).unwrap();
    j.settle(cx);
}
