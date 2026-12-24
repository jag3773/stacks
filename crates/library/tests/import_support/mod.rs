//! A vault as an import sees it, to plan imports into it and to play what they write.

#![allow(dead_code)] // each test file uses its own part

use std::collections::BTreeMap;

use library::{
    importers::{
        self, Record,
        plan::{Extras, ImportOptions, ImportPlan, VaultNote, plan_import},
    },
    names::name_value,
    settings::{ImportChoices, Settings},
};
use logic::{
    front::{PropertyValue, set_property},
    lang::in_english,
    path::VaultPath,
};

/// The files of the vault, by path.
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

    /// The plan of the import of a file, its messages in English.
    pub fn plan(&self, file_name: &str, bytes: &[u8], choices: &ImportChoices) -> ImportPlan {
        let importer = importers::detect(bytes, file_name).unwrap();
        // The real search, by path and then by name, comes with the import that writes.
        let find = |wanted: &str| {
            let name = wanted.rsplit(['/', '\\']).next()?;
            self.files.keys().find(|p| p.rsplit('/').next() == Some(name)).map(|p| path(p))
        };
        let options = ImportOptions { settings: &self.settings, choices, find_attachment: &find };
        in_english(|| plan_import(importer, importer.parse(bytes).unwrap(), &self.notes(), &options)).unwrap()
    }

    /// Writes what a plan says, with the properties by which notes are found again. `most` notes at most.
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
