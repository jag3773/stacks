//! Importing a Better BibTeX JSON export. Ported from the plugin's `zotero.test.ts`, up to the point where
//! notes are written.

mod import_support;

use std::collections::BTreeMap;

use import_support::{Vault, path};
use library::{
    importers::{
        Importer, Record,
        plan::{DuplicateNote, ImportPlan, KeyChange, MatchedBy, MissingAttachment},
    },
    metadata::types::ReferenceData,
    names::PersonName,
    settings::{CollectionRule, ImportChoices},
    zotero::{Zotero, zotero_name},
};
use logic::{front::PropertyValue, lang::in_english};
use serde_json::json;

const EXPORT: &[u8] = include_bytes!("fixtures/importers/zotero.json");

fn note_of(front: &str, title: &str, key: &str, annotations: &str) -> String {
    format!(
        "---\n{front}\n---\n# {title}\n## Metadata\n> [!info]\n> - URL:: \n> - [Item in Zotero](zotero://select/library/items/{key})\n\n\
         ## Annotations\n{annotations}\n%% Import Date: 2023-02-04 %%\n"
    )
}

/// A vault shaped like a library of Zotero Integration, in the middle of its move.
fn vault() -> Vault {
    let highlight = "> Highlighted 2024-03-01\n> A passage.";
    let mut vault = Vault::with(&[
        // Matched by its title alone.
        ("References/someTalk.md", "---\ntitle: A Talk Found By Title\n---\n# A Talk Found By Title\n"),
        // From a group library.
        (
            "References/groupItem.md",
            "---\n{}\n---\n# Group\n[Item in Zotero](zotero://select/groups/123/items/GGGGGGG1)\n",
        ),
        ("References/notFromZotero.md", "---\ncitekey: mine2025\ntitle: My Own\n---\n# My Own\n"),
        ("archive/zotero/doeExampleBook2006.pdf", "%PDF"),
    ]);
    for (path, front, title, key, annotations) in [
        // Named by its citekey, with highlights; the collection of the reading workflow says Queued.
        (
            "References/doeExampleBook2006.md",
            "cssclass: literature-note\naliases:\n  - Example Book",
            "Example Book",
            "AAAAAAA1",
            highlight,
        ),
        // Named by an old citekey: only the zotero:// link leads to the item.
        ("References/smithOldKey2020.md", "aliases: [Changed Key Article]", "Changed Key Article", "AAAAAAA2", ""),
        // A second note for the first item, from an earlier import.
        ("References/doeExampleBook2006a.md", "{}", "Example Book (old)", "AAAAAAA1", ""),
        // Its item is not in Zotero any more.
        ("References/deletedItem.md", "{}", "Deleted", "ZZZZZZZ9", ""),
        // The quotes Zotero Integration does not escape.
        (
            "References/brokenYaml2023.md",
            "cssclass: literature-note\naliases:\n  - \"Broken \"Yaml\" Post\"\ncitekey: brokenYaml2023",
            "Broken Yaml Post",
            "AAAAAAA6",
            "",
        ),
    ] {
        vault.add(path, &note_of(front, title, key, annotations));
    }
    vault
}

fn choices() -> ImportChoices {
    let status = |status: &str| CollectionRule::Status { status: status.into() };
    let collections =
        [("Queued", status("queued")), ("Read", status("processed")), ("References", CollectionRule::Drop)];
    ImportChoices {
        collections: collections.map(|(name, rule)| (name.to_string(), rule)).into(),
        tag_rules: "Own = owned: true\n_reviewing = status: reviewing\nReviewed-in-* = status: processed".into(),
        fallback_status: "shelved".into(),
        annotated_status: "processed".into(),
        rename_to_current_keys: true,
        ..ImportChoices::default()
    }
}

fn records(export: &[u8]) -> Vec<Record> {
    in_english(|| Zotero.parse(export)).unwrap().records
}

fn updated<'a>(plan: &'a ImportPlan, name: &str) -> &'a library::importers::plan::PlannedUpdate {
    plan.updates.iter().find(|u| u.note.stem() == name).unwrap()
}

#[test]
fn items_map_to_the_fields_and_roles_of_the_library() {
    let records = records(EXPORT);
    let data: Vec<&ReferenceData> = records.iter().map(|r| &r.data).collect();
    let book = data[0];
    assert_eq!(book.kind, "book");
    assert_eq!(book.authors, ["Jane Doe"]);
    assert_eq!(book.translators, ["Gijs de Lange"]);
    let translator = PersonName {
        given: Some("Gijs".into()),
        particle: Some("de".into()),
        family: Some("Lange".into()),
        ..PersonName::default()
    };
    assert_eq!(book.names.translators, [Some(translator)]);
    assert_eq!(book.isbn.as_deref(), Some("9780143128373"));
    assert_eq!(book.date.as_deref(), Some("2006-03"));
    assert_eq!(book.place.as_deref(), Some("Chicago"));
    assert_eq!(records[0].added.as_deref(), Some("2022-12-14"));
    assert_eq!(data[1].doi.as_deref(), Some("10.1000/abc"), "a DOI kept in Extra");
    assert_eq!(data[1].journal.as_deref(), Some("Journal of Things"));
    assert_eq!(data[1].pages.as_deref(), Some("1-10"));
    assert_eq!(data[2].names.authors, [Some(PersonName::literal("ACM SIGCHI"))], "a name of one field stays whole");
    assert_eq!(data[3].accessed.as_deref(), Some("2024-01-02"));
    assert_eq!(data[5].kind, "article", "blog posts are articles");
    assert_eq!(data[5].journal.as_deref(), Some("A Blog"));
    assert_eq!(zotero_name(&json!({"firstName": "", "lastName": "aabatayo"})), Some(PersonName::literal("aabatayo")));
    let untitled = self::records(br#"{"items": [{"key": "K", "itemType": "book"}]}"#);
    assert_eq!(untitled[0].data.title, "", "no title proposes none");
}

#[test]
fn the_plan_has_matches_doubles_group_and_deleted_items_and_repairs() {
    let plan = vault().plan("zotero-export.json", EXPORT, &choices());
    let r = &plan.report;
    assert_eq!(plan.source, "Zotero");
    assert_eq!(r.items, 6, "attachments are not items");
    let matched = [(MatchedBy::FileName, 2), (MatchedBy::ZoteroLink, 1), (MatchedBy::Title, 1)];
    assert_eq!(r.matched, BTreeMap::from(matched));
    for (name, by) in [
        ("doeExampleBook2006", MatchedBy::FileName),
        ("brokenYaml2023", MatchedBy::FileName),
        ("smithOldKey2020", MatchedBy::ZoteroLink),
        ("someTalk", MatchedBy::Title),
    ] {
        assert_eq!(updated(&plan, name).matched_by, by, "{name}");
    }
    assert_eq!(updated(&plan, "smithOldKey2020").rename_to, Some(path("References/smithNewKey2020.md")));
    let double = DuplicateNote {
        note: path("References/doeExampleBook2006a.md"),
        kept: path("References/doeExampleBook2006.md"),
        citekey: "doeExampleBook2006".into(),
    };
    assert_eq!(r.duplicate_notes, [double]);
    assert_eq!(r.group_notes, [path("References/groupItem.md")]);
    assert_eq!(r.missing_from_export, [path("References/deletedItem.md")]);
    assert_eq!(r.repaired_notes, [path("References/brokenYaml2023.md")]);
    assert_eq!(r.duplicate_records.iter().map(|d| d.citekey.as_str()).collect::<Vec<_>>(), ["dupInZotero2019a"]);
    assert_eq!(plan.creates.iter().map(|c| c.path.as_str()).collect::<Vec<_>>(), ["References/newItemNoNote2024.md"]);
    assert_eq!(r.snapshots_left_in_zotero, 1);
    let missing =
        MissingAttachment { citekey: "doeExampleBook2006".into(), path: "/Users/x/Downloads/scan.pdf".into() };
    assert_eq!(r.attachments_not_in_vault, [missing]);
    let unmapped: Vec<_> = r.unmapped.iter().map(|(field, records)| (field.as_str(), records.len())).collect();
    assert_eq!(unmapped, [("callNumber", 1), ("extra", 1), ("shortTitle", 1)]);
    assert_eq!(r.collections, ["Climate", "Queued", "Read", "References"]);

    // What the notes receive.
    let doe = &updated(&plan, "doeExampleBook2006").extras;
    assert_eq!(doe.attachments, [path("archive/zotero/doeExampleBook2006.pdf")]);
    assert_eq!(doe.zotero.as_deref(), Some("zotero://select/library/items/AAAAAAA1"));
    assert_eq!(doe.added.as_deref(), Some("2022-12-14"));
    assert_eq!(doe.tag_properties, [("owned".to_string(), PropertyValue::Bool(true))]);
    assert_eq!(updated(&plan, "smithOldKey2020").extras.citekey, "smithNewKey2020", "a renamed note takes the new key");
    assert_eq!(plan.creates[0].extras.notes, ["<p>A <b>Zotero</b> note.</p>"]);
    let repaired = updated(&plan, "brokenYaml2023").repaired.as_ref().unwrap();
    assert_eq!(
        repaired.properties,
        [
            ("cssclass".to_string(), "literature-note".into()),
            ("citekey".to_string(), "brokenYaml2023".into()),
            ("aliases".to_string(), vec!["Broken Yaml Post".to_string()].into()),
        ]
    );
}

#[test]
fn a_status_comes_from_a_tag_then_highlights_then_collections_then_the_fallback() {
    let vault = vault();
    let plan = vault.plan("e.json", EXPORT, &choices());
    let status = |name: &str| updated(&plan, name).extras.status.clone().unwrap();
    assert_eq!(status("doeExampleBook2006"), "reviewing", "_reviewing is listed before Reviewed-in-*");
    assert_eq!(status("smithOldKey2020"), "processed", "the collection Read");
    assert_eq!(status("someTalk"), "queued", "the collection Queued");
    assert_eq!(plan.creates[0].extras.status.as_deref(), Some("shelved"), "the fallback; References is dropped");

    let no_rules = ImportChoices { tag_rules: String::new(), ..choices() };
    let plan = vault.plan("e.json", EXPORT, &no_rules);
    let doe = &updated(&plan, "doeExampleBook2006").extras;
    assert_eq!(doe.status.as_deref(), Some("processed"), "highlights beat the collection Queued");
    let conflict = &plan.report.status_conflicts[0];
    assert_eq!(conflict.detail, "queued by collection, but already annotated; set processed");
    assert_eq!(doe.collections, ["Climate"]);
    assert_eq!(doe.tags, ["Own", "Reviewed-in-2024", "_reviewing", "Leadership"], "without rules, tags stay tags");
    let plan = vault.plan("e.json", EXPORT, &ImportChoices { automatic_tags: false, ..no_rules });
    assert_eq!(updated(&plan, "doeExampleBook2006").extras.tags, ["Own", "Reviewed-in-2024", "_reviewing"]);
}

#[test]
fn a_second_import_creates_and_renames_nothing() {
    let mut vault = vault();
    vault.apply(&vault.clone().plan("e.json", EXPORT, &choices()), 99);
    for renamed in ["smithNewKey2020", "acmTalk2021", "newItemNoNote2024"] {
        assert!(vault.files.contains_key(&format!("References/{renamed}.md")), "{renamed}");
    }
    let again = vault.plan("e.json", EXPORT, &choices());
    assert!(again.creates.is_empty());
    assert!(again.updates.iter().all(|u| u.rename_to.is_none()));
    assert_eq!(again.report.matched.get(&MatchedBy::FileName), Some(&5));
}

#[test]
fn without_renaming_the_keys_that_changed_are_reported() {
    let plan = vault().plan("e.json", EXPORT, &ImportChoices { rename_to_current_keys: false, ..choices() });
    let change = |note: &str, citekey: &str| KeyChange {
        note: path(note),
        citekey: citekey.into(),
        renamed: false,
        reason: None,
    };
    assert_eq!(
        plan.report.key_changes,
        [change("References/smithOldKey2020.md", "smithNewKey2020"), change("References/someTalk.md", "acmTalk2021")]
    );
    assert_eq!(updated(&plan, "smithOldKey2020").extras.citekey, "smithOldKey2020", "the file name stays the key");
}

/// Plans an export of a few items into a few notes, renaming; items are (key, type, citekey, title).
fn plan(items: &[(&str, &str, &str, &str)], notes: &[(&str, &str)], create: bool) -> ImportPlan {
    let items: Vec<_> = items
        .iter()
        .map(
            |(key, kind, citekey, title)| json!({"key": key, "itemType": kind, "citationKey": citekey, "title": title}),
        )
        .collect();
    let export = json!({ "items": items }).to_string();
    let choices = ImportChoices { rename_to_current_keys: true, create_missing: create, ..ImportChoices::default() };
    Vault::with(notes).plan("e.json", export.as_bytes(), &choices)
}

#[test]
fn a_citekey_that_names_another_note_is_never_taken_by_a_rename() {
    let notes = [
        ("References/old.md", "[x](zotero://select/library/items/KKKKKKK1)"),
        ("References/other.md", "---\ntitle: Unrelated\n---\n"),
    ];
    let plan = plan(&[("KKKKKKK1", "book", "Other", "T")], &notes, true);
    // "Other" is first of all the name of other.md; old.md is then a double, and is not renamed onto it.
    assert_eq!(plan.updates[0].note, path("References/other.md"));
    assert_eq!(plan.updates[0].rename_to, None);
    assert_eq!(plan.report.duplicate_notes[0].note, path("References/old.md"));
}

#[test]
fn a_title_two_items_share_finds_no_note() {
    let items =
        [("KKKKKKK1", "bookSection", "a2020", "Introduction"), ("KKKKKKK2", "bookSection", "b2021", "Introduction")];
    assert!(plan(&items, &[("References/n.md", "---\ntitle: Introduction\n---\n")], false).updates.is_empty());
}

#[test]
fn two_renames_never_take_the_same_name() {
    let notes = [
        ("References/old1.md", "zotero://select/library/items/KKKKKKK1"),
        ("References/old2.md", "zotero://select/library/items/KKKKKKK2"),
    ];
    // A corrupt export, with one citekey on two items.
    let plan = plan(&[("KKKKKKK1", "book", "same", "One"), ("KKKKKKK2", "book", "same", "Two")], &notes, false);
    let to: Vec<_> = plan.updates.iter().map(|u| u.rename_to.clone()).collect();
    assert_eq!(to, [Some(path("References/same.md")), None]);
    assert_eq!(plan.report.key_changes[1].reason, Some("a note with that name exists"));
}

#[test]
fn the_notes_of_a_group_are_never_taken_by_a_personal_item() {
    let notes = [
        ("References/Shared Book.md", "---\ntitle: Shared Book\n---\n[x](zotero://select/groups/123/items/GGGGGGG1)"),
        ("References/sharedKey.md", "[x](zotero://select/groups/123/items/GGGGGGG2)"),
    ];
    let items = [("PPPPPPP1", "book", "personal2020", "Shared Book"), ("PPPPPPP2", "book", "sharedKey", "Other")];
    let plan = plan(&items, &notes, true);
    assert!(plan.updates.is_empty());
    assert_eq!(plan.report.group_notes, notes.map(|(p, _)| path(p)));
    let created: Vec<_> = plan.creates.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(created, ["References/personal2020.md"], "another item with the same title gets its own note");
    assert_eq!(plan.report.not_created, ["sharedKey"], "and none takes the name of a group's note");
}
