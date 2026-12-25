//! Undoing an import from its backup.

use std::cell::RefCell;

use logic::{lang::tr, path::VaultPath};

use crate::{
    importers::undo::ImportBackup,
    library::{Exclusive, Library},
    traits::LibraryError,
};

/// What an undo did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Undone {
    /// Notes that have their text again.
    pub restored: usize,
    /// Created notes moved to the trash.
    pub trashed: usize,
    /// Notes left as they are: gone, changed since the import, or whose old place is taken.
    pub skipped: Vec<String>,
}

/// Undoes an import: the names first, then the texts, then the created notes go to the trash. An undo cut
/// short by an error, or a kill, is finished by another. The setting `lastImportBackup` is then emptied, if
/// it named this backup.
pub async fn undo(library: &Library, backup_path: &VaultPath) -> Result<Undone, LibraryError> {
    let turn = library.exclusive().await?;
    let backup: ImportBackup = serde_json::from_str(&turn.vault().read(backup_path)?).map_err(|e| {
        let why = tr("is not the backup of an import", "n'est pas la sauvegarde d'un import");
        LibraryError::Invalid(format!("{backup_path} {why}: {e}"))
    })?;
    let undone = carry_out(&turn, &backup).map_err(|e| match e {
        LibraryError::Cancelled => e,
        e => {
            let why = tr("The undo is not finished; run it again", "L'annulation n'est pas finie ; relancez-la");
            LibraryError::Io(format!("{why}. {e}"))
        }
    })?;
    if turn.settings().last_import_backup == backup_path.as_str() {
        turn.change_settings(|s| s.last_import_backup.clear())?;
    }
    Ok(undone)
}

fn carry_out(turn: &Exclusive, backup: &ImportBackup) -> Result<Undone, LibraryError> {
    // A note the disk refuses to read must not pass for one that is gone.
    let failed = RefCell::new(None);
    let steps = backup.undo(|path| {
        let path = VaultPath::new(path).ok()?;
        match turn.vault().read(&path) {
            Ok(text) => Some(text),
            Err(LibraryError::NotFound(_)) => None,
            // Something is there that is not a note of the import.
            Err(LibraryError::Invalid(_)) => Some("\0".to_string()),
            Err(e) => {
                failed.borrow_mut().get_or_insert(e);
                None
            }
        }
    });
    if let Some(e) = failed.into_inner() {
        return Err(e);
    }
    let (vault, moved) = (turn.vault(), backup.moved());
    let mut undone = Undone { skipped: steps.skipped, ..Undone::default() };
    for r in &steps.renames {
        let (from, to) = (VaultPath::new(&r.from)?, VaultPath::new(&r.to)?);
        turn.assert_active()?;
        vault.rename_and_relink(&to, &from)?;
    }
    for note in &steps.restores {
        let path = VaultPath::new(&note.path)?;
        let restore = |now: &str| match note.is_ours(now, &moved) {
            true => Ok(note.text.clone()),
            false => Err(LibraryError::Changed(path.clone())),
        };
        match turn.edit_text(&path, restore) {
            Ok(_) => undone.restored += 1,
            Err(e @ (LibraryError::Io(_) | LibraryError::Cancelled)) => return Err(e),
            Err(_) => undone.skipped.push(note.path.clone()),
        }
    }
    for note in &steps.trash {
        let path = VaultPath::new(note)?;
        match vault.read(&path) {
            Ok(now) if backup.created_is_ours(note, &now, &moved) => {
                turn.assert_active()?;
                match vault.trash_as_read(&path, now.as_bytes()) {
                    Err(LibraryError::Changed(_)) => undone.skipped.push(note.clone()),
                    done => {
                        done?;
                        undone.trashed += 1;
                    }
                }
            }
            Err(e @ LibraryError::Io(_)) => return Err(e),
            _ => undone.skipped.push(note.clone()),
        }
    }
    Ok(undone)
}
