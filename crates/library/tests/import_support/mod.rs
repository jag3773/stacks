#![allow(dead_code)]

use std::collections::BTreeMap;

use library::{
    importers::{
        self, Record,
        plan::{Extras, ImportOptions, ImportPlan, VaultNote, plan_import},
    },
    names::name_value,
    settings::{CollectionRule, ImportChoices, Settings},
};
use logic::{
    front::{PropertyValue, set_property},
    lang::in_english,
    path::VaultPath,
};

#[derive(Clone, Default)]
pub struct Vault {
    pub files: BTreeMap<String, String>,
    pub settings: Settings,
}

pub fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

impl Vault {
    pub fn with(files: &[(&str, &str)]) -> Vault {
        let files = files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect();
        Vault { files, settings: Settings::default() }
    }

    pub fn add(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_string(), text.to_string());
    }

    fn notes(&self) -> Vec<VaultNote> {
        let in_folder = |path: &&String| path.starts_with("References/") && path.ends_with(".md");
        self.files.keys().filter(in_folder).map(|p| VaultNote::read(path(p), &self.files[p])).collect()
    }

    pub fn plan(&self, file_name: &str, bytes: &[u8], choices: &ImportChoices) -> ImportPlan {
        let importer = importers::detect(bytes, file_name).unwrap();
        let find = |wanted: &str| {
            let name = wanted.rsplit(['/', '\\']).next()?;
            self.files.keys().find(|p| p.rsplit('/').next() == Some(name)).map(|p| path(p))
        };
        let options = ImportOptions { settings: &self.settings, choices, find_attachment: &find };
        in_english(|| plan_import(importer, importer.parse(bytes).unwrap(), &self.notes(), &options)).unwrap()
    }

    pub fn apply(&mut self, plan: &ImportPlan, most: usize) {
        for u in plan.updates.iter().take(most) {
            let text = self.files.remove(u.note.as_str()).unwrap();
            let text = filled(&text, &u.record, &u.extras);
            self.files.insert(u.rename_to.as_ref().unwrap_or(&u.note).to_string(), text);
        }
        for c in plan.creates.iter().take(most.saturating_sub(plan.updates.len())) {
            let text = filled(&format!("# {}\n", c.record.data.title), &c.record, &c.extras);
            assert!(self.files.insert(c.path.to_string(), text).is_none(), "{} is taken", c.path);
        }
    }
}

fn filled(note: &str, record: &Record, extras: &Extras) -> String {
    let data = &record.data;
    let names = |names: &[Option<library::names::PersonName>]| {
        PropertyValue::List(names.iter().flatten().map(|n| name_value(n, true)).collect())
    };
    let text = |s: &Option<String>| s.clone().map_or(PropertyValue::Null, PropertyValue::Text);
    let mut out = note.to_string();
    for (key, value) in [
        ("citekey", PropertyValue::Text(extras.citekey.clone())),
        ("title", PropertyValue::Text(data.title.clone())),
        ("authors", names(&data.names.authors)),
        ("editors", names(&data.names.editors)),
        ("year", data.year.map_or(PropertyValue::Null, |y| PropertyValue::Number(y.into()))),
        ("doi", text(&data.doi)),
        ("isbn", text(&data.isbn)),
        ("zotero", text(&extras.zotero)),
    ] {
        let empty = logic::front::get_property(&out, key).is_none_or(|old| old.is_empty());
        if empty && !value.is_empty() {
            out = set_property(&out, key, &value);
        }
    }
    out
}

pub const ZOTERO_EXPORT: &[u8] = include_bytes!("../fixtures/importers/zotero.json");

pub fn zotero_note(front: &str, title: &str, key: &str, annotations: &str) -> String {
    format!(
        "---\n{front}\n---\n# {title}\n## Metadata\n> [!info]\n> - URL:: \n> - [Item in Zotero](zotero://select/library/items/{key})\n\n\
         ## Annotations\n{annotations}\n%% Import Date: 2023-02-04 %%\n"
    )
}

pub fn zotero_files() -> Vec<(String, String)> {
    let highlight = "> Highlighted 2024-03-01\n> A passage.";
    let mut files: Vec<(String, String)> = [
        ("References/someTalk.md", "---\ntitle: A Talk Found By Title\n---\n# A Talk Found By Title\n"),
        (
            "References/groupItem.md",
            "---\n{}\n---\n# Group\n[Item in Zotero](zotero://select/groups/123/items/GGGGGGG1)\n",
        ),
        ("References/notFromZotero.md", "---\ncitekey: mine2025\ntitle: My Own\n---\n# My Own\n"),
        ("archive/zotero/doeExampleBook2006.pdf", "%PDF"),
    ]
    .map(|(path, text)| (path.to_string(), text.to_string()))
    .into();
    for (path, front, title, key, annotations) in [
        (
            "References/doeExampleBook2006.md",
            "cssclass: literature-note\naliases:\n  - Example Book",
            "Example Book",
            "AAAAAAA1",
            highlight,
        ),
        ("References/smithOldKey2020.md", "aliases: [Changed Key Article]", "Changed Key Article", "AAAAAAA2", ""),
        ("References/doeExampleBook2006a.md", "{}", "Example Book (old)", "AAAAAAA1", ""),
        ("References/deletedItem.md", "{}", "Deleted", "ZZZZZZZ9", ""),
        (
            "References/brokenYaml2023.md",
            "cssclass: literature-note\naliases:\n  - \"Broken \"Yaml\" Post\"\ncitekey: brokenYaml2023",
            "Broken Yaml Post",
            "AAAAAAA6",
            "",
        ),
    ] {
        files.push((path.to_string(), zotero_note(front, title, key, annotations)));
    }
    files
}

pub fn zotero_choices() -> ImportChoices {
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
