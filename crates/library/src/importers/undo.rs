use std::collections::{BTreeMap, HashMap};

use logic::path::VaultPath;
use regex::Captures;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::plan::ImportPlan;
use crate::js::{decode_uri, re, trim};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportBackup {
    pub version: u32,
    pub date: String,
    pub report_path: String,
    pub created: Vec<String>,
    pub modified: Vec<SavedNote>,
    pub renamed: Vec<Renamed>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Stopped>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub created_written: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedNote {
    pub path: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopped {
    pub done: usize,
    pub total: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UndoSteps {
    pub renames: Vec<Renamed>,
    pub restores: Vec<SavedNote>,
    pub trash: Vec<String>,
    pub skipped: Vec<String>,
}

pub fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub struct Moved(HashMap<String, usize>);

impl Moved {
    fn of(renamed: &[Renamed]) -> Moved {
        let mut names: HashMap<String, usize> = HashMap::new();
        for (i, r) in renamed.iter().enumerate() {
            let keys = [name_key(&r.from), name_key(&r.to)];
            for known in keys.iter().filter_map(|key| names.get(key).copied()).collect::<Vec<_>>() {
                names.values_mut().filter(|name| **name == known).for_each(|name| *name = i);
            }
            names.extend(keys.map(|key| (key, i)));
        }
        Moved(names)
    }

    pub fn normal(&self, text: &str) -> String {
        if self.0.is_empty() {
            return text.to_string();
        }
        let link = re!(r"(\[\[)([^\[\]|#\n\\]+)|(\]\()(<[^<>#\n]+>|[^()<>#\s]+)");
        let one_way = |m: &Captures| {
            let part = |i: usize| m.get(i).map_or("", |part| part.as_str());
            let target = if part(3).is_empty() { part(2).to_string() } else { decoded(part(4)) };
            match self.0.get(&name_key(&target)) {
                Some(i) => format!("{}{}\0{i}", part(1), part(3)),
                None => part(0).to_string(),
            }
        };
        link.replace_all(text, one_way).into_owned()
    }

    pub fn touches(&self, text: &str) -> bool {
        self.normal(text) != text
    }

    pub fn mark(&self, text: &str) -> String {
        fingerprint(&self.normal(text))
    }
}

fn decoded(destination: &str) -> String {
    let path = destination.trim_start_matches('<').trim_end_matches('>');
    decode_uri(path).unwrap_or_else(|| path.to_string())
}

fn name_key(path: &str) -> String {
    let key = VaultPath::new(trim(path).trim_start_matches('/')).map_or_else(|_| path.to_lowercase(), |p| p.fold_key());
    let name = key.rsplit('/').next().unwrap_or_default();
    name.strip_suffix(".md").unwrap_or(name).to_string()
}

impl SavedNote {
    pub fn is_ours(&self, now: &str, moved: &Moved) -> bool {
        let same = |written: &String| moved.mark(now) == *written || moved.normal(now) == moved.normal(&self.text);
        self.written.as_ref().is_none_or(same)
    }

    fn only_links(&self, moved: &Moved) -> bool {
        self.written.as_ref().is_some_and(|written| moved.mark(&self.text) == *written)
    }
}

impl ImportBackup {
    pub fn new(plan: &ImportPlan, date: &str, text: impl Fn(&VaultPath) -> Option<String>) -> ImportBackup {
        let saved = |note: &VaultPath| Some(SavedNote { path: note.to_string(), text: text(note)?, written: None });
        let modified = plan.updates.iter().filter_map(|update| saved(&update.note)).collect();
        ImportBackup { version: 1, date: date.to_string(), modified, ..ImportBackup::default() }
    }

    pub fn moved(&self) -> Moved {
        Moved::of(&self.renamed)
    }

    pub fn created_is_ours(&self, path: &str, now: &str, moved: &Moved) -> bool {
        self.created_written.get(path).is_none_or(|written| moved.mark(now) == *written)
    }

    pub fn undo(&self, text: impl Fn(&str) -> Option<String>) -> UndoSteps {
        let names = self.moved();
        let mut steps = UndoSteps::default();
        let mut moved: HashMap<&str, Option<&str>> = HashMap::new();
        let mut blocked: Vec<Renamed> = Vec::new();
        for r in self.renamed.iter().rev() {
            let place = |path: &'_ str| match moved.get(path) {
                Some(place) => *place,
                None => text(path).is_some().then_some(""),
            };
            let (at_new, at_old) = (place(&r.to), place(&r.from));
            let at_home = |place: &str| {
                let now = text(if place.is_empty() { &r.from } else { place });
                let saved = self.modified.iter().find(|note| note.path == r.from && note.written.is_some());
                saved.zip(now).is_some_and(|(saved, now)| saved.is_ours(&now, &names))
            };
            match (at_new, at_old) {
                (Some(source), None) => {
                    let source = if source.is_empty() { r.to.as_str() } else { source };
                    moved.insert(&r.from, Some(source));
                    moved.insert(&r.to, None);
                    steps.renames.push(r.clone());
                }
                (_, Some(place)) if at_home(place) => {}
                _ => {
                    steps.skipped.push(r.to.clone());
                    blocked.push(r.clone());
                }
            }
        }
        let elsewhere = Moved::of(&blocked);
        let blocked = |path: &str| blocked.iter().any(|r| r.from == path);
        for note in self.modified.iter().filter(|note| !blocked(&note.path)) {
            let now = match moved.get(note.path.as_str()) {
                Some(place) => place.and_then(&text),
                None => text(&note.path),
            };
            let free = note.written.is_none() || !elsewhere.touches(&note.text);
            let settled = steps.renames.is_empty() || !names.touches(&note.text);
            match now.filter(|now| free && note.is_ours(now, &names)) {
                Some(now) if now == note.text && settled => {}
                Some(_) => steps.restores.push(note.clone()),
                None if note.only_links(&names) => {}
                None => steps.skipped.push(note.path.clone()),
            }
        }
        for path in &self.created {
            match text(path) {
                Some(now) if self.created_is_ours(path, &now, &names) => steps.trash.push(path.clone()),
                Some(_) => steps.skipped.push(path.clone()),
                None => {}
            }
        }
        steps
    }
}
