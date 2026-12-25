//! Free names, and moving files to them.

use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, Library, Properties, after, edit::with_properties};
use crate::traits::LibraryError;

/// A note and the citekey it was named by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub citekey: String,
    pub path: VaultPath,
}

/// `name.ext`, then `name 1.ext`, `name 2.ext`…
fn numbered(folder: &VaultPath, name: &str, ext: &str, n: usize) -> Result<VaultPath, LibraryError> {
    let number = if n == 0 { String::new() } else { format!(" {n}") };
    let dot = if ext.is_empty() { "" } else { "." };
    Ok(folder.join(&format!("{name}{number}{dot}{ext}"))?)
}

/// The extension of a file as it is spelled.
pub(super) fn extension_as_written(file: &VaultPath) -> &str {
    file.name()[file.stem().len()..].trim_start_matches('.')
}

impl Library {
    /// A path of the folder no file has, whatever its case or accent encoding: `name.ext`, or with a
    /// number. `except` is a file that may keep its name.
    pub fn free_path(
        &self,
        folder: &VaultPath,
        name: &str,
        ext: &str,
        except: Option<&VaultPath>,
    ) -> Result<VaultPath, LibraryError> {
        let except = except.map(VaultPath::fold_key);
        let mut n = 0;
        loop {
            let path = numbered(folder, name, ext, n)?;
            if !self.vault().exists(&path) || except.as_ref() == Some(&path.fold_key()) {
                return Ok(path);
            }
            n += 1;
        }
    }

    /// Creates a file under the first free name. A name another program takes meanwhile is passed over.
    pub(super) fn create_free(
        &self,
        folder: &VaultPath,
        name: &str,
        ext: &str,
        bytes: &[u8],
    ) -> Result<VaultPath, LibraryError> {
        loop {
            let path = self.free_path(folder, name, ext, None)?;
            match self.vault().create(&path, bytes) {
                // Not taken by a file: something else is in the way, and another number would not help.
                Err(LibraryError::NameTaken(_)) if self.vault().exists(&path) => {}
                done => return done.map(|()| path),
            }
        }
    }
}

impl Exclusive<'_> {
    /// Moves a file into a folder under a name, or that name with a number, and every link to it follows,
    /// except to a file of the inbox whose name another file has. It gives the file's new path.
    pub fn move_to(&self, file: &VaultPath, folder: &VaultPath, name: &str) -> Result<VaultPath, LibraryError> {
        let mut own = Some(file);
        loop {
            let path = self.free_path(folder, name, extension_as_written(file), own)?;
            if path == *file {
                return Ok(path);
            }
            self.assert_active()?;
            // A link by a name two files share was made for the one that was there before this one came.
            let moved = match self.is_in_inbox(file) && self.links().shares_name(file) {
                true => self.vault().rename(file, &path),
                false => self.vault().rename_and_relink(file, &path),
            };
            match moved {
                Ok(()) => {
                    self.follow(file, &path);
                    if let Some(kept) = self.kept.as_ref().filter(|_| path.is_note()) {
                        kept.moved(file, &path, self.vault().read(&path).unwrap_or_default());
                    }
                    return Ok(path);
                }
                // Where the disk tells case apart, its own name in other letters may be another file's.
                Err(LibraryError::NameTaken(_)) if self.vault().exists(&path) => own = None,
                // Another program moved it first: the file there is not this work's.
                Err(LibraryError::NotFound(gone)) if gone == *file => return Err(LibraryError::NotFound(gone)),
                // The file moved, and something after it failed.
                Err(e) if !self.vault().exists(file) && self.vault().exists(&path) => {
                    self.follow(file, &path);
                    let moved = tr(
                        "The file was renamed, but not every link to it:",
                        "Le fichier a été renommé, mais pas tous les liens vers lui :",
                    );
                    return Err(after(&format!("{moved} {path}."), e));
                }
                Err(e) => return Err(e),
            }
        }
    }

    /// What was just written about a file stays known under its new path.
    pub(super) fn follow(&self, from: &VaultPath, to: &VaultPath) {
        for r in self.reservations().iter_mut().filter(|r| r.note == *from) {
            r.note = to.clone();
        }
    }

    /// Edits the properties of a note, then moves it into `folder` under the name `edit` gives, with the
    /// citekey. When it cannot move, its properties are put back.
    pub(super) fn edit_and_move(
        &self,
        note: &VaultPath,
        folder: &VaultPath,
        mut edit: impl FnMut(&mut Properties) -> Result<(String, String), LibraryError>,
    ) -> Result<Named, LibraryError> {
        let mut named = (String::new(), String::new());
        let edited = self.rewrite(
            note,
            with_properties(|p| {
                named = edit(p)?;
                Ok(())
            }),
        )?;
        let (name, citekey) = named;
        let failed = match self.move_to(note, folder, &name) {
            Ok(path) => return Ok(Named { citekey, path }),
            Err(e) => e,
        };
        let Some(edited) = edited.filter(|_| self.vault().exists(note)) else { return Err(failed) };
        // Another program may have saved the note since: its text then stays.
        if self.replace(note, &edited.after, &edited.before) == Ok(true) {
            return Err(failed);
        }
        let done = tr(
            "The properties were written, but the note keeps its name:",
            "Les propriétés ont été écrites, mais la note garde son nom :",
        );
        Err(after(&format!("{done} {note}."), failed))
    }
}
