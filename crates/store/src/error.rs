//! Why an operation on the vault did not happen. In every case, nothing was overwritten.

use std::{fmt, io};

use logic::{
    lang::{io_reason, tr},
    path::{PathError, VaultPath},
};

#[derive(Debug)]
pub enum StoreError {
    /// Something already has this name, whatever its case or accent encoding.
    NameTaken(VaultPath),
    NotFound(VaultPath),
    /// The file is no longer the one that was read: read it again and merge.
    ChangedOnDisk(VaultPath),
    /// Not UTF-8, or binary. Such a file is never written as text.
    NotText(VaultPath),
    /// A folder, a pipe or a device where a file was expected.
    NotAFile(VaultPath),
    /// The path leads out of the vault, or to a place nothing may write: `.obsidian`.
    Outside(VaultPath),
    /// The system refuses it to this user.
    Denied(VaultPath),
    /// The text given is not a path in a vault.
    BadPath(PathError),
    Io(VaultPath, io::Error),
    /// The index cannot be used. The vault itself is fine.
    Index(String),
}

impl StoreError {
    /// What the disk answered about `path`.
    pub(crate) fn from_io(path: &VaultPath, e: io::Error) -> StoreError {
        let path = path.clone();
        match e.kind() {
            io::ErrorKind::NotFound => StoreError::NotFound(path),
            io::ErrorKind::AlreadyExists => StoreError::NameTaken(path),
            io::ErrorKind::PermissionDenied => StoreError::Denied(path),
            _ => StoreError::Io(path, e),
        }
    }
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (path, why) = match self {
            StoreError::NameTaken(p) => (p, tr("this name is already taken", "ce nom est déjà pris")),
            StoreError::NotFound(p) => (p, tr("not found", "introuvable")),
            StoreError::ChangedOnDisk(p) => (p, tr("changed on disk", "modifié sur le disque")),
            StoreError::NotText(p) => (p, tr("not a text file", "pas un fichier texte")),
            StoreError::NotAFile(p) => (p, tr("not a file", "pas un fichier")),
            StoreError::Outside(p) => (p, tr("outside what Stacks may write", "hors de ce que Stacks peut écrire")),
            StoreError::Denied(p) => (p, tr("access denied", "accès refusé")),
            StoreError::BadPath(e) => return write!(f, "{e}"),
            StoreError::Io(p, e) => return write!(f, "{}: {}", shown(p), io_reason(e)),
            StoreError::Index(e) => return write!(f, "{}: {e}", tr("index", "index")),
        };
        write!(f, "{}: {why}", shown(path))
    }
}

/// The vault's own folder has no path: it is named.
fn shown(path: &VaultPath) -> &str {
    if path.is_root() { tr("the vault", "le coffre") } else { path.as_str() }
}

impl std::error::Error for StoreError {}

impl From<PathError> for StoreError {
    fn from(e: PathError) -> Self {
        StoreError::BadPath(e)
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Index(e.to_string())
    }
}
