use crate::shell::settings_page::{Row, Section};
use ::library::settings::{PLUGIN_FOLDER, SETTINGS_PATH};
use library_settings::LibraryRow;

use super::*;
use crate::views::library::ask::Ask;

#[gpui::test]
fn automations_stay_off_beside_the_plugin(cx: &mut TestAppContext) {
    let (root, shell, cx, _config) = start(cx, "library-plugin");
    let other = root.join("Vault");
    write(&other, &format!("{PLUGIN_FOLDER}/manifest.json"), "{}");
    write(&other, "Note.md", "# Note\n");
    let plugin = |root: &Path| {
        files(&root.join(".obsidian")).into_iter().map(|f| (fs::read(&f).unwrap(), f)).collect::<Vec<_>>()
    };
    let before = plugin(&other);
    shell.update_in(cx, |s, window, cx| s.set_vault(other.clone(), window, cx));
    settle(cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
    let (server, tablet) = (crossref(), other.join(".tablet"));
    ask(&shell, &server, cx);
    settings(&other, &format!(r#"{{"tabletFolder": {:?}, "sendStatus": "reading"}}"#, tablet.to_str().unwrap()), cx);
    let source =
        |status: &str| format!("---\ndoi: 10.5555/quiet\nstatus: {status}\nattachments: [\"[[a.pdf]]\"]\n---\n");
    write(&other, "References/a.md", &source("queued"));
    write(&other, "References/attachments/a.pdf", "%PDF-1.4 of the vault");
    pass(1000, cx);
    write(&other, "References/a.md", &source("reading"));
    write(&other, "Inbox/clip.md", "---\nurl: https://quiet.example/page\n---\n");
    write(&other, ".tablet/a.pdf", "%PDF-1.4 of the tablet");
    for _ in 0..10 {
        pass(5000, cx);
    }
    assert!(server.asked().is_empty() && other.join("Inbox/clip.md").exists());
    assert_eq!(fs::read_to_string(other.join("References/a.md")).unwrap(), source("reading"));
    assert_eq!(fs::read_to_string(other.join("References/attachments/a.pdf")).unwrap(), "%PDF-1.4 of the vault");
    assert_eq!(fs::read_to_string(tablet.join("a.pdf")).unwrap(), "%PDF-1.4 of the tablet");
    for file in ["Inbox/clip.md", "References/a.md", "References/attachments/a.pdf", SETTINGS_PATH] {
        fs::remove_file(other.join(file)).unwrap();
    }
    watch(cx);
    shell.update_in(cx, |s, window, cx| s.open_settings(Some(Section::Library), window, cx));
    settle(cx);
    assert!(cx.debug_bounds("settings-automations-note").is_some(), "why it is off");
    assert!(cx.debug_bounds("settings-process-inbox-note").is_some(), "and what is off with it");
    click("settings-process-inbox-switch", cx);
    assert!(!other.join(SETTINGS_PATH).exists());
    click("settings-automations-switch", cx);
    assert!(shell.read_with(cx, |s, _| s.dialog_of::<Ask>().is_some()));
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()) && !other.join(SETTINGS_PATH).exists());
    click("settings-automations-switch", cx);
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(shell.read_with(cx, |s, _| s.dialog.is_none() && s.may_automate()));
    assert!(fs::read_to_string(other.join(SETTINGS_PATH)).unwrap().contains("\"automations\": true"));
    click("settings-automations-switch", cx);
    assert!(!shell.read_with(cx, |s, _| s.may_automate()));
    assert_eq!(plugin(&other), before, "nothing is written under .obsidian");
}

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
    pick("filename-format", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("{{year}} {{title}}");
    cx.simulate_keystrokes("tab");
    settle(cx);
    assert_eq!(set(&shell, cx).filename_format, "{{year}} {{title}}");
    assert_eq!(shell.read_with(cx, |s, _| s.settings.sel.map(Row::key)), Some("attachment-filename-format"));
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
    pick("status", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("progress");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(set(&shell, cx).prop(::library::properties::PropertyKey::Status), "progress");
    pick("stale-days", cx);
    cx.simulate_keystrokes("enter");
    cx.simulate_input("soon");
    click("settings-find", cx);
    assert!(shell.read_with(cx, |s, _| s.settings.edit.is_none() && s.told(Tone::Failed, "whole number")));
    assert_eq!(set(&shell, cx).health_stale_days, 365.);
    cx.simulate_input("crossref");
    settle(cx);
    let found = shell.read_with(cx, |s, cx| s.settings_rows(cx));
    assert_eq!(found, [Row::Library(LibraryRow::named("crossref-mailto").unwrap())]);
}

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
