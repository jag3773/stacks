//! Operations on reference notes, ported from the plugin's `vault.test.ts` and `manual.test.ts`, and what
//! must hold when names clash, files change under the library, or the disk refuses half way.

#[path = "../common/mod.rs"]
mod common;
mod hooked;

mod attach;
mod complete;
mod create;
mod edit;
mod identity;
mod kindle;
mod refresh;
mod rename;

use std::sync::Arc;

use common::*;
use hooked::Hooked;
use library::{
    library::{Library, VaultLinks},
    metadata::types::ReferenceData,
    settings::Settings,
};
use logic::front::{PropertyValue, get_property};

/// A library over a vault in memory, on the last day of January 2026.
struct Setup {
    vault: Arc<Hooked>,
    clock: Arc<FixedClock>,
    library: Library,
}

fn setup(files: &[(&str, &str)], change: impl FnOnce(&mut Settings)) -> Setup {
    let mut settings = Settings::default();
    change(&mut settings);
    let vault = Arc::new(Hooked::new(MemoryVault::with(files)));
    let clock = Arc::new(FixedClock::at(2026, 1, 31));
    let links = Arc::new(VaultLinks::new(vault.clone()));
    let library = Library::new(vault.clone(), links, clock.clone(), settings);
    Setup { vault, clock, library }
}

/// The same with the default settings.
fn with(files: &[(&str, &str)]) -> Setup {
    setup(files, |_| {})
}

impl Setup {
    fn text(&self, p: &str) -> String {
        self.vault.disk.text(p).unwrap_or_else(|| panic!("no {p} in {:?}", self.vault.disk.paths()))
    }

    /// A property of a note as text.
    fn prop(&self, p: &str, key: &str) -> Option<String> {
        get_property(&self.text(p), key).map(|v| v.text())
    }

    fn list(&self, p: &str, key: &str) -> Vec<String> {
        get_property(&self.text(p), key).map(|v| v.items()).unwrap_or_default()
    }

    fn paths(&self) -> Vec<String> {
        self.vault.disk.paths()
    }
}

fn texts(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn text(s: &str) -> PropertyValue {
    PropertyValue::from(s)
}

/// A book by Ada Lovelace, 1843.
fn book(title: &str) -> ReferenceData {
    ReferenceData {
        kind: "book".into(),
        title: title.into(),
        authors: texts(&["Ada Lovelace"]),
        family_names: texts(&["Lovelace"]),
        year: Some(1843),
        source: "test".into(),
        ..ReferenceData::default()
    }
}

/// The app runs the library on its background threads: nothing of it may be tied to one.
#[test]
fn the_library_and_its_work_can_go_to_any_thread() {
    fn any_thread<T: Send + 'static>(_: T) {}
    fn shared<T: Send + Sync + 'static>(_: &T) {}
    let library = with(&[]).library;
    shared(&library);
    any_thread(async move {
        let notes = vec![path("a.md")];
        let work = async |note| library.exclusive().await?.regenerate_citekey(&note).map(|_| true);
        library::batch::run_batch(notes, work, || false, |_, _, _| {}).await
    });
}
