//! What an import wrote, kept so that it can be undone, and what undoing it does.

use std::collections::HashMap;

use logic::path::VaultPath;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::plan::ImportPlan;

/// Everything one import wrote. It is saved before the first write and again as the import goes, so that one
/// that is cut short can be undone. The plugin reads and writes the same JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportBackup {
    pub version: u32,
    pub date: String,
    /// The note that holds the report of the import.
    pub report_path: String,
    /// The notes it created.
    pub created: Vec<String>,
    /// The notes it changed, under their paths before any rename.
    pub modified: Vec<SavedNote>,
    pub renamed: Vec<Renamed>,
    /// Set when it was stopped before its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<Stopped>,
}

/// A note before the import.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedNote {
    pub path: String,
    pub text: String,
    /// The `fingerprint` of the text the import wrote there. The plugin does not have it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

/// How many notes were done, of how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopped {
    pub done: usize,
    pub total: usize,
}

/// What undoing an import does, in this order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UndoSteps {
    pub renames: Vec<Renamed>,
    /// Notes that take the text they had.
    pub restores: Vec<SavedNote>,
    /// Notes to move to the trash.
    pub trash: Vec<String>,
    /// Notes left as they are: gone, changed since the import, or whose old place is taken.
    pub skipped: Vec<String>,
}

/// What tells whether a note is still as the import wrote it.
pub fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

impl ImportBackup {
    /// The backup of a plan before it writes anything. `text` gives the text of a note.
    pub fn new(plan: &ImportPlan, date: &str, text: impl Fn(&VaultPath) -> Option<String>) -> ImportBackup {
        let saved = |note: &VaultPath| Some(SavedNote { path: note.to_string(), text: text(note)?, written: None });
        let modified = plan.updates.iter().filter_map(|update| saved(&update.note)).collect();
        ImportBackup { version: 1, date: date.to_string(), modified, ..ImportBackup::default() }
    }

    /// How to undo the import. `text` gives the text of a note as it is now, `None` when it is gone.
    pub fn undo(&self, text: impl Fn(&str) -> Option<String>) -> UndoSteps {
        let mut steps = UndoSteps::default();
        // Where the text of each path is, once the renames before it are done; `None` when none is there.
        let mut moved: HashMap<&str, Option<&str>> = HashMap::new();
        let mut blocked = Vec::new();
        for r in self.renamed.iter().rev() {
            let place = |path: &'_ str| match moved.get(path) {
                Some(place) => *place,
                None => text(path).is_some().then_some(""),
            };
            let (at_new, at_old) = (place(&r.to), place(&r.from));
            match (at_new, at_old) {
                (Some(source), None) => {
                    let source = if source.is_empty() { r.to.as_str() } else { source };
                    moved.insert(&r.from, Some(source));
                    moved.insert(&r.to, None);
                    steps.renames.push(r.clone());
                }
                // The note at the old place is another one: the saved text must not replace it.
                _ => {
                    steps.skipped.push(r.to.clone());
                    blocked.push(r.from.as_str());
                }
            }
        }
        for note in self.modified.iter().filter(|note| !blocked.contains(&note.path.as_str())) {
            let now = match moved.get(note.path.as_str()) {
                Some(place) => place.and_then(&text),
                None => text(&note.path),
            };
            let unchanged = |now: &String| note.written.as_ref().is_none_or(|written| fingerprint(now) == *written);
            match now.filter(unchanged) {
                Some(now) if now == note.text => {}
                Some(_) => steps.restores.push(note.clone()),
                None => steps.skipped.push(note.path.clone()),
            }
        }
        steps.trash = self.created.iter().filter(|path| text(path).is_some()).cloned().collect();
        steps
    }
}
