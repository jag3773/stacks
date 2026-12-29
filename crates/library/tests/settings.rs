//! Reading and writing the settings, ported from the plugin's `settings.test.ts`, with what the app adds.
//! `plugin-defaults.json` is what the plugin itself writes for its defaults. The cases on the base that
//! shows the library are in `settings_base.rs`.

mod common;

use common::*;
use library::{
    properties::PropertyKey::*,
    settings::{
        BibFormat, CiteFormat, CollectionRule, PLUGIN_SETTINGS_PATH, SETTINGS_PATH, Settings, load, peek, setting_path,
    },
    traits::LibraryError,
};
use serde_json::{Value, json};

const PLUGIN_DEFAULTS: &str = include_str!("fixtures/settings/plugin-defaults.json");

fn read(value: Value) -> Settings {
    Settings::from_json(&value.to_string()).unwrap()
}

fn sent(file: &str, sent_at: &str) -> Value {
    json!({
        "file": file, "attachment": format!("A/{file}"), "note": format!("R/{file}.md"), "vaultHash": "v",
        "externalHash": "e", "externalSize": 1, "externalMtime": 1, "sentAt": sent_at
    })
}

#[test]
fn a_base_setting_names_its_file_trimmed_and_normalized_or_nothing() {
    let named = |s| setting_path(s).map(|p| p.to_string());
    assert_eq!(named("  Bases//Stacks.base ").as_deref(), Some("Bases/Stacks.base"));
    assert_eq!(named("/Stacks.base").as_deref(), Some("Stacks.base"));
    assert_eq!([named("   "), named("/"), named("../x")], [None, None, None]);
}

#[test]
fn settings_reloaded_from_disk_the_disk_wins_this_devices_tablet_records_are_kept_and_a_bad_file_is_ignored() {
    let current = read(json!({
        "libraryBase": "Library.base", "statuses": ["queued", "done"],
        "tabletSent": { "a.pdf": sent("a.pdf", "2026-11-01"), "b.pdf": sent("b.pdf", "2026-11-02") },
        "app": { "automations": false }
    }));
    let on_disk = json!({
        "libraryBase": "Stacks.base", "statuses": ["queued", "reading", "done"],
        "tabletSent": { "b.pdf": sent("b.pdf", "2020-01-01"), "c.pdf": sent("c.pdf", "2026-11-03") },
        "propertyNames": { "pdf": "scan" }
    });
    let fresh = current.reloaded(&on_disk.to_string()).unwrap();
    assert_eq!(fresh.library_base, "Stacks.base");
    assert_eq!(fresh.statuses, ["queued", "reading", "done"]);
    // This device's records win; one only on disk is added.
    assert_eq!(fresh.tablet_sent.keys().collect::<Vec<_>>(), ["a.pdf", "b.pdf", "c.pdf"]);
    assert_eq!(fresh.tablet_sent["b.pdf"].sent_at, "2026-11-02");
    // The same migrations as at the start.
    assert_eq!(fresh.legacy_pdf_property, "scan");
    assert_eq!(fresh.citation_style, "", "defaults fill what the file leaves out");
    assert!(!fresh.app.automations, "a file that does not say changes nothing");
    for bad in ["null", "", "\"\"", "{not json", "[]", "3", "{\"libraryBase\": \"Sta"] {
        assert_eq!(current.reloaded(bad), None, "{bad}");
    }
}

#[test]
fn defaults_are_the_plugins_written_the_same_way() {
    let mut value: Value = serde_json::from_str(&Settings::default().to_json().unwrap()).unwrap();
    assert_eq!(value.as_object_mut().unwrap().shift_remove("app"), Some(json!({ "automations": true })));
    assert_eq!(serde_json::to_string_pretty(&value).unwrap(), PLUGIN_DEFAULTS);
    assert_eq!(Settings::from_json("{}").unwrap(), Settings::default());
}

#[test]
fn a_round_trip_keeps_every_value_and_the_keys_it_does_not_know() {
    let written = json!({
        "referencesFolder": "Sources", "zNew": [1, { "b": 2.5, "a": null }], "aNew": "é",
        "propertyNames": { "title": "name", "mood": "humeur" }, "healthStaleDays": 30.5,
        "exportFormat": "biblatex", "citeFormat": "both",
        "zoteroImport": { "zoteroWins": true, "later": 1, "collections": {
            "Own": { "kind": "drop" }, "To read": { "kind": "status", "status": "queued" }, "Kept": { "kind": "collection" }
        } },
        "tabletSent": { "a.pdf": sent("a.pdf", "2026-11-01") },
        "app": { "automations": false, "theme": "x" }
    });
    let s = read(written.clone());
    assert_eq!((s.export_format, s.cite_format), (BibFormat::BibLatex, CiteFormat::Both));
    assert_eq!(s.zotero_import.collections["Own"], CollectionRule::Drop);
    assert_eq!((s.prop(Title), s.prop(LastHighlighted)), ("name", "last_highlighted"));
    let text = s.to_json().unwrap();
    let back: Value = serde_json::from_str(&text).unwrap();
    for (key, value) in written.as_object().unwrap() {
        match (value, &back[key]) {
            (Value::Object(inner), found) => inner.iter().for_each(|(k, v)| assert_eq!(&found[k], v, "{key}.{k}")),
            (value, found) => assert_eq!(found, value, "{key}"),
        }
    }
    assert!(text.find("zNew") < text.find("aNew"), "unknown keys keep their order");
    assert!(text.contains("\"externalSize\": 1,"), "whole numbers have no decimal point");
    assert_eq!(Settings::from_json(&text).unwrap(), s);
}

#[test]
fn a_value_of_the_wrong_type_takes_its_default_and_leaves_the_others() {
    let s = read(json!({
        "statuses": "queued", "urlProperties": 3, "exportFormat": "docx", "citeFormat": "nonsense", "colorMap": 1,
        "libraryBase": [], "citationStyle": 3, "healthStaleDays": -1, "tabletSent": [], "authorsAsLinks": "no",
        "healthStaleStatuses": ["queued", 2], "preferredFormats": [".PDF", 1, "docx"], "zoteroImport": "x",
        "bibliographyImport": { "automaticTags": 1, "tagRules": "a = b: c", "collections": { "x": { "kind": "?" } } },
        "propertyNames": { "title": 4, "doi": "digitalId", "year": "" }, "app": 3, "inboxFolder": "In"
    }));
    let d = Settings::default();
    assert_eq!((&s.statuses, &s.url_properties), (&d.statuses, &d.url_properties));
    assert_eq!((s.export_format, s.cite_format), (BibFormat::CslJson, CiteFormat::Pandoc));
    assert_eq!((&s.color_map, s.health_stale_days, s.authors_as_links), (&d.color_map, 365., true));
    assert_eq!((s.library_base.as_str(), s.citation_style.as_str()), ("", ""));
    assert_eq!(s.health_stale_statuses, ["queued"]);
    assert_eq!(s.preferred_formats, ["pdf", "docx"]);
    assert_eq!((&s.zotero_import, &s.app), (&d.zotero_import, &d.app));
    assert_eq!((s.bibliography_import.automatic_tags, s.bibliography_import.tag_rules.as_str()), (true, "a = b: c"));
    assert!(s.tablet_sent.is_empty() && s.bibliography_import.collections.is_empty());
    assert_eq!((s.prop(Title), s.prop(Doi), s.prop(Year)), ("title", "digitalId", "year"));
    assert_eq!(s.inbox_folder, "In");
}

#[test]
fn the_references_folder_is_never_the_whole_vault() {
    for folder in [json!(""), json!("  "), json!(" / "), json!(null)] {
        assert_eq!(read(json!({ "referencesFolder": folder })).references_folder, "References");
    }
}

#[test]
fn the_old_pdf_field_becomes_the_legacy_property() {
    let s = read(json!({ "propertyNames": { "pdf": " scan " } }));
    assert_eq!(s.legacy_pdf_property, "scan");
    assert!(!s.to_json().unwrap().contains("\"pdf\": \""), "the field is gone");
    let both = json!({ "propertyNames": { "pdf": "scan" }, "legacyPdfProperty": "file" });
    assert_eq!(read(both).legacy_pdf_property, "file");
    assert_eq!(read(json!({ "legacyPdfProperty": " " })).legacy_pdf_property, "pdf");
}

#[test]
fn a_first_run_copies_the_plugins_settings_and_never_writes_there() {
    let plugin = r#"{"referencesFolder":"Sources","future":1}"#;
    let vault = MemoryVault::with(&[(PLUGIN_SETTINGS_PATH, plugin)]);
    let seen = peek(&vault).unwrap();
    assert!(vault.log().is_empty(), "a look writes nothing");
    let s = load(&vault).unwrap();
    assert_eq!(s, seen);
    assert_eq!((s.references_folder.as_str(), s.app.automations), ("Sources", false));
    assert_eq!(vault.text(SETTINGS_PATH), Some(s.to_json().unwrap()));
    assert_eq!(vault.log(), [(Op::Create, SETTINGS_PATH.to_string())]);
    // From then on the app's own file is read, whatever the plugin's becomes.
    vault.put(PLUGIN_SETTINGS_PATH, "{}");
    assert_eq!(load(&vault).unwrap(), s);
    Settings { inbox_folder: "In".into(), ..s }.save(&vault).unwrap();
    assert_eq!(load(&vault).unwrap().inbox_folder, "In");
    assert_eq!(vault.text(PLUGIN_SETTINGS_PATH).as_deref(), Some("{}"));
}

#[test]
fn automations_start_off_only_beside_the_plugin() {
    let alone = MemoryVault::new();
    assert_eq!(load(&alone).unwrap(), Settings::default());
    assert!(alone.log().is_empty(), "nothing is written until a setting changes");
    let beside = [(".obsidian/plugins/stacks/main.js", "")];
    assert!(!load(&MemoryVault::with(&beside)).unwrap().app.automations);
    let silent = MemoryVault::with(&[beside[0], (SETTINGS_PATH, "{}")]);
    assert!(!load(&silent).unwrap().app.automations, "a file that does not say");
    let chosen = MemoryVault::with(&[beside[0], (SETTINGS_PATH, r#"{"app":{"automations":true}}"#)]);
    assert!(load(&chosen).unwrap().app.automations);
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_and_stays() {
    for at in [SETTINGS_PATH, PLUGIN_SETTINGS_PATH] {
        let vault = MemoryVault::with(&[(at, "{\"referencesFolder\": \"So")]);
        assert!(matches!(load(&vault), Err(LibraryError::Invalid(why)) if why.contains(at)));
        assert!(vault.log().is_empty());
    }
    let marked = MemoryVault::with(&[(SETTINGS_PATH, "\u{feff}{\"inboxFolder\": \"In\"}")]);
    assert_eq!(load(&marked).unwrap().inbox_folder, "In");
}
