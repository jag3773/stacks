use logic::path::VaultPath;

use super::{Library, Properties};
use crate::traits::LibraryError;

pub(super) struct Edited {
    pub before: String,
    pub after: String,
}

impl Library {
    pub fn edit_text(
        &self,
        note: &VaultPath,
        edit: impl FnMut(&str) -> Result<String, LibraryError>,
    ) -> Result<bool, LibraryError> {
        Ok(self.rewrite(note, edit)?.is_some())
    }

    pub(super) fn rewrite(
        &self,
        note: &VaultPath,
        mut edit: impl FnMut(&str) -> Result<String, LibraryError>,
    ) -> Result<Option<Edited>, LibraryError> {
        for _ in 0..2 {
            let before = self.vault().read(note)?;
            let after = edit(&before)?;
            if after == before {
                return Ok(None);
            }
            if self.replace(note, &before, &after)? {
                return Ok(Some(Edited { before, after }));
            }
        }
        Err(LibraryError::Changed(note.clone()))
    }

    pub(super) fn replace(&self, note: &VaultPath, before: &str, after: &str) -> Result<bool, LibraryError> {
        let _turn = self.writing();
        self.assert_active()?;
        if let Some(kept) = &self.kept {
            kept.may_rewrite(note, before, after)?;
        }
        match self.vault().replace(note, before.as_bytes(), after.as_bytes()) {
            Err(LibraryError::Changed(_)) => Ok(false),
            done => {
                done?;
                if let Some(kept) = &self.kept {
                    kept.rewrote(note, before, after);
                }
                Ok(true)
            }
        }
    }

    pub(crate) fn trash_unchanged(&self, note: &VaultPath, text: &str) -> Result<(), LibraryError> {
        let _turn = self.writing();
        if self.vault().read(note)? != text {
            return Err(LibraryError::Changed(note.clone()));
        }
        self.assert_active()?;
        self.vault().trash_as_read(note, text.as_bytes())?;
        if let Some(kept) = &self.kept {
            kept.trashed(note, text);
        }
        Ok(())
    }

    pub fn edit_properties(
        &self,
        note: &VaultPath,
        edit: impl FnMut(&mut Properties) -> Result<(), LibraryError>,
    ) -> Result<bool, LibraryError> {
        self.edit_text(note, with_properties(edit))
    }
}

pub(super) fn with_properties(
    mut edit: impl FnMut(&mut Properties) -> Result<(), LibraryError>,
) -> impl FnMut(&str) -> Result<String, LibraryError> {
    move |text| {
        let old = Properties::of(text)?;
        let mut new = old.clone();
        edit(&mut new)?;
        new.write(&old, text)
    }
}
