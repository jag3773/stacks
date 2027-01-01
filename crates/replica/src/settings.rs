//! How a vault of this computer is synced, in one file of the configuration folder. It holds no key: those are in the
//! keychain, or in the file the user chose.

use std::path::{Path, PathBuf};

use logic::{lang::tr, sync::filter::Rules};
use platform::config::{self, File};
use serde::{Deserialize, Serialize};
use sync::{SyncError, VaultId, bucket::s3::Place};

/// Where this device keeps the keys of a vault.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeysIn {
    #[default]
    Keychain,
    /// A file only its user can read, for a computer that has no keychain: a server, most often.
    File,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The vault's folder.
    pub root: PathBuf,
    pub vault: VaultId,
    pub place: Place,
    /// This device, as the others show it.
    pub name: String,
    /// One rule a line, as `logic::sync::filter` reads them.
    pub rules: Vec<String>,
    /// Whether a server that offers no post-quantum key exchange is accepted. What is sent is sealed in any case.
    #[serde(default)]
    pub classical: bool,
    #[serde(default)]
    pub keys: KeysIn,
    /// The app syncs while it is open. `stacks-sync` does not look at it.
    #[serde(default = "yes")]
    pub on: bool,
}

fn yes() -> bool {
    true
}

impl Settings {
    fn file(root: &Path) -> File {
        File::Sync(config::folder_id(root))
    }

    /// `None` if this folder is not synced.
    pub fn load(root: &Path) -> Result<Option<Settings>, SyncError> {
        let path = config::path(Settings::file(root));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(SyncError::State(format!("{}: {e}", path.display()))),
        };
        // Said, and never taken for a vault that is not synced: it would be set up a second time.
        let read = serde_json::from_str(&text).map(Some);
        read.map_err(|e| SyncError::State(format!("{}: {e}", path.display())))
    }

    pub fn save(&self) -> Result<(), SyncError> {
        self.rules()?;
        let text = serde_json::to_string_pretty(self).map_err(|e| SyncError::State(e.to_string()))?;
        config::save(Settings::file(&self.root), &text).map_err(|e| SyncError::State(e.to_string()))
    }

    pub(crate) fn forget(&self) {
        config::forget(Settings::file(&self.root));
    }

    pub fn rules(&self) -> Result<Rules, SyncError> {
        Rules::parse(&self.rules).map_err(|e| SyncError::State(e.to_string()))
    }

    /// What the user must be told of these rules, if anything.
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
