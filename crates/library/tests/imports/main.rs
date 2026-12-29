//! Imports from the file to the notes, their report and their undo. Ported from the cases of the plugin's
//! `zotero.test.ts` and `importers.test.ts` that write to a vault, then what must hold when the disk refuses,
//! the program is killed, or the user writes at the same time.

#[path = "../common/mod.rs"]
mod common;
mod crashing;
#[path = "../import_support/mod.rs"]
mod import_support;

mod files;
mod hostile;
mod kills;
mod meanwhile;
mod zotero;

use std::{collections::BTreeMap, sync::Arc};

use common::*;
use crashing::Crashing;
use import_support::{ZOTERO_EXPORT, zotero_choices, zotero_files};
use library::{
    file_import,
    importers::plan::ImportPlan,
    library::{Library, VaultLinks},
    settings::{ImportChoices, SETTINGS_PATH, Settings},
    traits::LibraryError,
    zotero_import::{self, Imported, Run, Undone},
};
use logic::{front::get_property, lang::in_english, path::VaultPath};

struct Setup {
    vault: Arc<Crashing>,
    library: Library,
    choices: ImportChoices,
}

const EXPORT_PATH: &str = "zotero-export.json";

fn setup(files: &[(&str, &str)], choices: ImportChoices) -> Setup {
    let vault = Arc::new(Crashing::new(MemoryVault::with(files)));
    let links = Arc::new(VaultLinks::new(vault.clone()));
    let clock = Arc::new(FixedClock::at(2026, 1, 31));
    let library = Library::new(vault.clone(), links, clock, Settings::default());
    Setup { vault, library, choices }
}

/// The library of Zotero Integration, its export, and what the user chose.
fn zotero_setup(more: &[(&str, &str)]) -> Setup {
    let mut files = zotero_files();
    files.push((EXPORT_PATH.into(), String::from_utf8(ZOTERO_EXPORT.to_vec()).unwrap()));
    files.extend(more.iter().map(|(path, text)| (path.to_string(), text.to_string())));
    let files: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).collect();
    setup(&files, ImportChoices { export_path: EXPORT_PATH.into(), ..zotero_choices() })
}

/// The import of the file at `path` with the usual choices.
fn file_setup(path: &str, files: &[(&str, &str)]) -> Setup {
    setup(files, ImportChoices { export_path: path.into(), ..ImportChoices::default() })
}

impl Setup {
    fn plan(&self) -> Result<ImportPlan, LibraryError> {
        in_english(|| match self.choices.export_path == EXPORT_PATH {
            true => zotero_import::plan(&self.library, &self.choices),
            false => file_import::plan(&self.library, &self.choices),
        })
        .map(|preview| preview.plan)
    }

    fn apply(&self, plan: &ImportPlan) -> Result<Imported, LibraryError> {
        self.apply_most(plan, usize::MAX)
    }

    /// The import, stopped once `most` notes are done.
    fn apply_most(&self, plan: &ImportPlan, most: usize) -> Result<Imported, LibraryError> {
        let done = std::sync::atomic::AtomicUsize::new(0);
        let mut progress = |n, _| done.store(n, std::sync::atomic::Ordering::SeqCst);
        let stop = || done.load(std::sync::atomic::Ordering::SeqCst) >= most;
        let run = Run { time: Some((12, 0)), progress: &mut progress, stop: &stop };
        in_english(|| common::run(zotero_import::apply(&self.library, plan, &self.choices, run)))
    }

    fn import(&self) -> Imported {
        self.apply(&self.plan().unwrap()).unwrap()
    }

    fn undo(&self, backup: &VaultPath) -> Result<Undone, LibraryError> {
        common::run(zotero_import::undo(&self.library, backup))
    }

    /// Undoes the import the settings name.
    fn undo_last(&self) -> Result<Undone, LibraryError> {
        self.undo(&path(&self.library.settings().last_import_backup))
    }

    fn text(&self, p: &str) -> String {
        self.vault.disk.text(p).unwrap_or_else(|| panic!("no {p} in {:?}", self.vault.disk.paths()))
    }

    fn has(&self, p: &str) -> bool {
        self.vault.disk.text(p).is_some()
    }

    /// A property as text; empty when there is none.
    fn prop(&self, p: &str, key: &str) -> String {
        get_property(&self.text(p), key).map(|v| v.text()).unwrap_or_default()
    }

    fn list(&self, p: &str, key: &str) -> Vec<String> {
        get_property(&self.text(p), key).map(|v| v.items()).unwrap_or_default()
    }

    /// Every file but the settings, the backups and the reports: what an undo must give back.
    fn files(&self) -> BTreeMap<String, String> {
        let own = |p: &String| *p == SETTINGS_PATH || p.starts_with(".stacks/") || p.contains(" import 2026-");
        self.vault.disk.paths().into_iter().filter(|p| !own(p)).map(|p| (p.clone(), self.text(&p))).collect()
    }
}

/// The text after the block of properties.
fn body(text: &str) -> &str {
    text.split_once("\n---\n").map_or(text, |(_, body)| body)
}

/// The app runs an import on its background threads.
#[test]
fn the_work_can_go_to_another_thread() {
    fn sendable<T: Send>(_: &T) {}
    let s = file_setup("a.bib", &[("a.bib", "@book{a, title = {A}}")]);
    let plan = s.plan().unwrap();
    let mut progress = |_, _| {};
    let run = Run { time: None, progress: &mut progress, stop: &|| false };
    sendable(&zotero_import::apply(&s.library, &plan, &s.choices, run));
    sendable(&zotero_import::undo(&s.library, &path("a.json")));
}
