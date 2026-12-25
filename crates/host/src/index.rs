//! The index of one vault, as several parts of a program share it: the app's lists, the library, searches.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use platform::config;
use store::{Index, StoreError, Vault, clean};

/// Two connections to the index, each used by one thread at a time: a question does not wait for a refresh.
/// A program opens one of these for a vault and shares it (`Arc`): a rename notes what it does in a file named
/// after the process, so two would write over each other's.
pub struct VaultIndex {
    vault: Vault,
    writer: Mutex<Index>,
    reader: Mutex<Index>,
    /// Held while files change name: what is saved meanwhile waits for its new name.
    gate: Mutex<()>,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

impl VaultIndex {
    /// The index of the vault at `root`, in the system's cache folder. It may be empty or behind: see
    /// `catch_up`.
    pub fn open(root: &Path) -> Result<VaultIndex, StoreError> {
        // Without a cache folder everything still works: the index is made again at each launch.
        VaultIndex::open_in(root, &config::cache_dir()).or_else(|_| {
            VaultIndex::open_in(root, &std::env::temp_dir().join(format!("stacks-index-{}", std::process::id())))
        })
    }

    pub fn open_in(root: &Path, cache: &Path) -> Result<VaultIndex, StoreError> {
        let vault = Vault::open(root)?;
        let (writer, reader) = (Index::attach(&vault, cache)?, Index::attach(&vault, cache)?);
        Ok(VaultIndex { vault, writer: Mutex::new(writer), reader: Mutex::new(reader), gate: Mutex::default() })
    }

    /// What a launch does once: removes what a killed write left, ends a rename that was cut short, and takes
    /// in what changed on the disk since.
    pub fn catch_up(&self) -> Result<(), StoreError> {
        clean::clean_up(self.vault.root());
        self.write(|index| {
            index.finish_renames()?;
            index.refresh().map(drop)
        })
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// A refresh may hold it for long.
    pub fn write<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        act(&mut lock(&self.writer))
    }

    pub fn read<T>(&self, act: impl FnOnce(&Index) -> T) -> T {
        act(&lock(&self.reader))
    }

    /// While it is held, no file changes name. Never ask for `write` with it in hand: a rename takes the two in
    /// the other order.
    pub fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.gate)
    }
}
