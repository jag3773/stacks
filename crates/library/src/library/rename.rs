use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, Library, Properties, after, edit::with_properties};
use crate::traits::LibraryError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub citekey: String,
    pub path: VaultPath,
}

fn numbered(folder: &VaultPath, name: &str, ext: &str, n: usize) -> Result<VaultPath, LibraryError> {
    let number = if n == 0 { String::new() } else { format!(" {n}") };
    let dot = if ext.is_empty() { "" } else { "." };
    Ok(folder.join(&format!("{name}{number}{dot}{ext}"))?)
}

pub(super) fn extension_as_written(file: &VaultPath) -> &str {
    file.name()[file.stem().len()..].trim_start_matches('.')
}

impl Library {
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
                Err(LibraryError::NameTaken(_)) if self.vault().exists(&path) => {}
                done => return done.map(|()| path),
            }
        }
    }
}

impl Exclusive<'_> {
    pub fn move_to(&self, file: &VaultPath, folder: &VaultPath, name: &str) -> Result<VaultPath, LibraryError> {
        let mut own = Some(file);
        loop {
            let path = self.free_path(folder, name, extension_as_written(file), own)?;
            if path == *file {
                return Ok(path);
            }
            self.assert_active()?;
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
                Err(LibraryError::NameTaken(_)) if self.vault().exists(&path) => own = None,
                Err(LibraryError::NotFound(gone)) if gone == *file => return Err(LibraryError::NotFound(gone)),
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

    pub(super) fn follow(&self, from: &VaultPath, to: &VaultPath) {
        for r in self.reservations().iter_mut().filter(|r| r.note == *from) {
            r.note = to.clone();
        }
    }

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
