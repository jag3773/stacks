#[path = "../common/mod.rs"]
mod common;
#[path = "../vault/hooked.rs"]
#[allow(dead_code)]
mod hooked;

mod attack;
mod bases;
mod batch;
mod check;
mod cite;
mod extract;
mod merge;
mod merge_choice;
mod merge_failures;
mod merge_hostile;
mod repair;
mod taken_back;

use std::sync::Arc;

use common::*;
use hooked::Hooked;
use library::{
    library::{Library, VaultLinks},
    settings::Settings,
    traits::VaultAccess,
};
use logic::front::get_property;

struct Setup {
    vault: Arc<Hooked>,
    library: Library,
}

fn library_over(vault: Arc<dyn VaultAccess>, settings: Settings) -> Library {
    let links = Arc::new(VaultLinks::new(vault.clone()));
    Library::new(vault, links, Arc::new(FixedClock::at(2026, 1, 31)), settings)
}

fn setup(files: &[(&str, &str)], change: impl FnOnce(&mut Settings)) -> Setup {
    let mut settings = Settings::default();
    change(&mut settings);
    let vault = Arc::new(Hooked::new(MemoryVault::with(files)));
    Setup { library: library_over(vault.clone(), settings), vault }
}

fn with(files: &[(&str, &str)]) -> Setup {
    setup(files, |_| {})
}

impl Setup {
    fn text(&self, p: &str) -> String {
        self.vault.disk.text(p).unwrap_or_else(|| panic!("no {p} in {:?}", self.vault.disk.paths()))
    }

    fn prop(&self, p: &str, key: &str) -> Option<String> {
        get_property(&self.text(p), key).map(|v| v.text())
    }

    fn list(&self, p: &str, key: &str) -> Vec<String> {
        get_property(&self.text(p), key).map(|v| v.items()).unwrap_or_default()
    }

    fn everything(&self) -> Vec<(String, String)> {
        self.vault.disk.paths().into_iter().map(|p| (p.clone(), self.text(&p))).collect()
    }
}
