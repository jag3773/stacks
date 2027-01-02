use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use logic::{lang::tr, sync::filter::Rules};
use platform::{
    config::{self, File},
    lock,
};
use serde::{Deserialize, Serialize};
use sync::{SyncError, VaultId, bucket::s3::Place};

use crate::SavedState;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeysIn {
    #[default]
    Keychain,
    File,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub root: PathBuf,
    pub vault: VaultId,
    pub place: Place,
    pub name: String,
    pub rules: Vec<String>,
    #[serde(default)]
    pub unapplied: Vec<Vec<String>>,
    #[serde(default)]
    pub classical: bool,
    #[serde(default)]
    pub keys: KeysIn,
    #[serde(default = "yes")]
    pub on: bool,
}

const PATIENCE: Duration = Duration::from_secs(5);
const ASK: Duration = Duration::from_millis(20);

fn alone(root: &Path) -> Result<std::fs::File, SyncError> {
    let file = SavedState::of(root).with_file_name("settings.lock");
    let start = Instant::now();
    loop {
        match lock::take(&file).map_err(|e| SyncError::State(e.to_string()))? {
            Some(lock) => return Ok(lock),
            None if start.elapsed() > PATIENCE => return Err(SyncError::InUse),
            None => std::thread::sleep(ASK),
        }
    }
}

fn yes() -> bool {
    true
}

impl Settings {
    fn file(root: &Path) -> File {
        File::Sync(config::folder_id(root))
    }

    pub fn load(root: &Path) -> Result<Option<Settings>, SyncError> {
        let path = config::path(Settings::file(root));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(SyncError::State(format!("{}: {e}", path.display()))),
        };
        let read = serde_json::from_str(&text).map(Some);
        read.map_err(|e| SyncError::State(format!("{}: {e}", path.display())))
    }

    pub fn save(&self) -> Result<(), SyncError> {
        self.rules()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| SyncError::State(e.to_string()))?;
        config::save(Settings::file(&self.root), &text).map_err(|e| SyncError::State(e.to_string()))
    }

    pub fn change(root: &Path, change: impl FnOnce(&mut Settings)) -> Result<Option<Settings>, SyncError> {
        let _alone = alone(root)?;
        let Some(mut settings) = Settings::load(root)? else { return Ok(None) };
        change(&mut settings);
        settings.save()?;
        Ok(Some(settings))
    }

    pub fn set_rules(&mut self, rules: Vec<String>) {
        if self.rules != rules {
            if !self.unapplied.contains(&rules) {
                self.unapplied.push(rules.clone());
            }
            self.rules = rules;
        }
    }

    pub(crate) fn forget(&self) {
        config::forget(Settings::file(&self.root));
    }

    pub fn rules(&self) -> Result<Rules, SyncError> {
        Rules::parse(&self.rules).map_err(|e| SyncError::State(e.to_string()))
    }

    pub fn warning(&self) -> Option<&'static str> {
        let git = logic::path::VaultPath::new(".git/index").ok()?;
        let synced = self.rules().ok()?.judge(&git, 0) == logic::sync::filter::Verdict::Synced;
        (synced && self.root.join(".git").exists()).then(|| {
            tr(
                "The .git folder is synced too. Two devices that use git at the same time can damage the repository: let git's own push and pull carry it.",
                "Le dossier .git est synchronisé aussi. Deux appareils qui utilisent git en même temps peuvent abîmer le dépôt : laissez le push et le pull de git le transporter.",
            )
        })
    }
}
