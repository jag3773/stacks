//! The library's settings page: the keys, and the rule of what the app does by itself.

use crate::shell::settings_page::{Row, Section};
use ::library::settings::{PLUGIN_FOLDER, SETTINGS_PATH};
use library_settings::LibraryRow;

use super::*;
use crate::views::library::ask::Ask;

/// Beside the plugin, the app does nothing by itself: the page says why, and turning it on is asked once.
#[gpui::test]
fn automations_stay_off_beside_the_plugin(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-plugin");
    let other = root.join("Coffre");
    write(&other, &format!("{PLUGIN_FOLDER}/manifest.json"), "{}");
    write(&other, "Note.md", "# Note\n");
    let plugin = |root: &Path| {
        files(&root.join(".obsidian")).into_iter().map(|f| (fs::read(&f).unwrap(), f)).collect::<Vec<_>>()
    };
    let before = plugin(&other);
    shell.update_in(cx, |s, window, cx| s.set_vault(other.clone(), window, cx));
    settle(cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
    // What the plugin acts on is left to it: a clip, a status, a source to complete, a PDF that comes back.
    let (server, tablet) = (crossref(), other.join(".tablette"));
    ask(&shell, &server, cx);
    settings(&other, &format!(r#"{{"tabletFolder": {:?}, "sendStatus": "reading"}}"#, tablet.to_str().unwrap()), cx);
    let source =
        |status: &str| format!("---\ndoi: 10.5555/quiet\nstatus: {status}\nattachments: [\"[[a.pdf]]\"]\n---\n");
    write(&other, "References/a.md", &source("queued"));
    write(&other, "References/attachments/a.pdf", "%PDF-1.4 du coffre");
    pass(1000, cx);
    write(&other, "References/a.md", &source("reading"));
    write(&other, "Inbox/clip.md", "---\nurl: https://quiet.example/page\n---\n");
    write(&other, ".tablette/a.pdf", "%PDF-1.4 de la tablette");
    for _ in 0..10 {
        pass(5000, cx);
    }
    assert!(server.asked().is_empty() && other.join("Inbox/clip.md").exists());
    assert_eq!(fs::read_to_string(other.join("References/a.md")).unwrap(), source("reading"));
    assert_eq!(fs::read_to_string(other.join("References/attachments/a.pdf")).unwrap(), "%PDF-1.4 du coffre");
    assert_eq!(fs::read_to_string(tablet.join("a.pdf")).unwrap(), "%PDF-1.4 de la tablette");
    // Turned on below, these would be acted on: the rest is about the switch.
    for file in ["Inbox/clip.md", "References/a.md", "References/attachments/a.pdf", SETTINGS_PATH] {
        fs::remove_file(other.join(file)).unwrap();
    }
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings(Some(Section::Library), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("settings-automations-note").is_some(), "why it is off");
    assert!(cx.debug_bounds("settings-process-inbox-note").is_some(), "and what is off with it");
    // One of those cannot be turned on alone.
    click("settings-process-inbox-switch", cx);
    assert!(!other.join(SETTINGS_PATH).exists());
    // Asked, and given up.
    click("settings-automations-switch", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()) && !other.join(SETTINGS_PATH).exists());
    // Asked, and wanted: it is written, and stays whatever is installed.
    click("settings-automations-switch", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none() && s.may_automate()));
    assert!(fs::read_to_string(other.join(SETTINGS_PATH)).unwrap().contains("\"automations\": true"));
    // Off again at once: nothing is asked for that.
    click("settings-automations-switch", cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
    assert_eq!(plugin(&other), before, "nothing is written under .obsidian");
}

/// Without the plugin they are on, and one click turns them off.
#[gpui::test]
fn automations_are_on_without_the_plugin(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "library-no-plugin");
    assert!(shell.read_with(cx, |s, _| s.may_automate()));
    shell.update_in(cx, |s, window, cx| s.open_settings(Some(Section::Library), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("settings-automations-note").is_none());
    click("settings-automations-switch", cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
}

/// The keyboard alone changes a switch, a choice and a text; leaving a text saves it, and the search finds a row.
#[gpui::test]
fn the_keyboard_changes_the_library(cx: &mut TestAppContext) {
    let (_root, shell, cx, _config) = start(cx, "library-keys");
    cx.update(|window, _| window.activate_window());
    let pick = |key: &str, cx: &mut Cx| {
        shell.update_in(cx, |s, window, cx| s.show_library_setting(key, window, cx));
        settle(cx);
    };
    pick("authors-as-links", cx);
    cx.simulate_keystrokes("space");
    settle(cx);
    assert!(!set(&shell, cx).authors_as_links);
    pick("default-status", cx);
    cx.simulate_keystrokes("right right");
    settle(cx);
    assert_eq!(set(&shell, cx).default_status, "reviewing");
    // Tab saves the text and goes on.
    pick("filename-format", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("{{year}} {{title}}");
    cx.simulate_keystrokes("tab");
    settle(cx);
    assert_eq!(set(&shell, cx).filename_format, "{{year}} {{title}}");
    assert_eq!(shell.read_with(cx, |s, _| s.settings.sel.map(Row::key)), Some("attachment-filename-format"));
    // Several lines: Enter makes a line, Ctrl+Enter saves.
    pick("color-map", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    cx.simulate_keystrokes("end enter");
    cx.simulate_input("purple: note, Rose");
    cx.simulate_keystrokes("secondary-enter");
    settle(cx);
    assert!(
        set(&shell, cx).color_map.starts_with("yellow: quote, Quote\npurple: note, Rose\nred:"),
        "{}",
        set(&shell, cx).color_map
    );
    // The property of a field.
    pick("status", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("état");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(set(&shell, cx).prop(::library::properties::PropertyKey::Status), "état");
    // A click elsewhere saves too; what cannot be is put back, and said.
    pick("stale-days", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("bientôt");
    click("settings-find", cx);
    assert!(shell.read_with(cx, |s, _| s.settings.edit.is_none() && s.told(Tone::Failed, "nombre entier")));
    assert_eq!(set(&shell, cx).health_stale_days, 365.);
    cx.simulate_input("crossref");
    settle(cx);
    let found = shell.read_with(cx, |s, cx| s.settings_rows(cx));
    assert_eq!(found, [Row::Library(LibraryRow::named("crossref-mailto").unwrap())]);
}

/// The message of an empty tablet folder names the group its setting is in.
#[test]
fn the_message_names_the_group_of_the_tablet_folder() {
    let table = include_str!("../../library_settings_table.rs");
    let group = table.split("spec!(\"tablet-folder\" ").nth(1).unwrap().split(' ').next().unwrap();
    let names = table.split(&format!("const {group}: Said = (")).nth(1).unwrap().split(')').next().unwrap();
    let (en, fr) = names.split_once(", ").unwrap();
    let said = include_str!("../../library_tablet.rs").split("No tablet folder is set.").nth(1).unwrap();
    let mut lines = said.lines();
    for (line, group) in [
        (lines.next(), format!("under {}", en.trim_matches('"'))),
        (lines.next(), format!("sous {}", fr.trim_matches('"'))),
    ] {
        assert!(line.unwrap().contains(&group), "{group}: {line:?}");
    }
}
