//! The folders of the vault that are disks of their own: a USB disk, a network share. Once one is unplugged, an empty
//! folder is left, or none: what it held is not there to see, and nobody deleted it.
//!
//! They are remembered on this computer, since a disk may be unplugged while no program syncs. One is never forgotten:
//! if its files were moved here for good, they are synced like the others, and only their deletions are not.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use logic::path::VaultPath;
use platform::atomic;
use store::Vault;
use sync::FolderError;

#[derive(Clone, Debug, Default)]
pub(super) struct Disks {
    /// One path a line; the vault's own folder is an empty one.
    file: Option<PathBuf>,
    known: Arc<Mutex<BTreeSet<VaultPath>>>,
}

impl Disks {
    pub fn load(file: &Path) -> Result<Disks, FolderError> {
        let text = match fs::read_to_string(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            text => text.map_err(unkept)?,
        };
        let path = |line: &str| if line.is_empty() { Some(VaultPath::root()) } else { VaultPath::new(line).ok() };
        let known = Arc::new(Mutex::new(text.lines().filter_map(path).collect()));
        Ok(Disks { file: Some(file.to_path_buf()), known })
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Those not there now. `found` were just seen.
    pub fn lost(&self, vault: &Vault, found: Vec<VaultPath>) -> Result<Vec<VaultPath>, FolderError> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let before = known.len();
        known.extend(found);
        if known.len() > before
            && let Some(file) = &self.file
        {
            let lines: String = known.iter().map(|path| format!("{path}\n")).collect();
            atomic::write(file, lines).map_err(unkept)?;
        }
        Ok(known.iter().filter(|path| !vault.is_disk(path)).cloned().collect())
    }

    /// `p` would be written where a disk is to come back, and be hidden by it.
    pub fn refuse(&self, vault: &Vault, p: &VaultPath) -> Result<(), FolderError> {
        let empty = |folder: &VaultPath| {
            fs::read_dir(vault.absolute(folder)).map_or(true, |mut entries| entries.next().is_none())
        };
        match self.lost(vault, Vec::new())?.iter().any(|disk| p.is_in(disk) && empty(disk)) {
            true => Err(FolderError::Io(p.clone(), away().to_owned())),
            false => Ok(()),
        }
    }
}

pub(super) fn away() -> &'static str {
    logic::lang::tr("its disk is not there", "son disque est absent")
}

fn unkept(e: std::io::Error) -> FolderError {
    FolderError::Io(VaultPath::root(), e.to_string())
}
