//! Changing the text of a note that others may change too.

use logic::path::VaultPath;

use super::{Library, Properties};
use crate::traits::LibraryError;

/// The text of a note before an edit, and after it.
pub(super) struct Edited {
    pub before: String,
    pub after: String,
}

impl Library {
    /// Replaces the text of a note by what `edit` makes of it. It says whether something changed; when
    /// nothing does, nothing is written. A note saved by another program meanwhile is read and edited once
    /// more, then given up: `Changed`. So `edit` may run twice.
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

    /// Writes a text over the one that was read; false, and nothing written, when the note has another by now.
    pub(super) fn replace(&self, note: &VaultPath, before: &str, after: &str) -> Result<bool, LibraryError> {
        let _turn = self.writing();
        self.assert_active()?;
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

    /// Sends a note to the trash with the text it had when it was read; `Changed` when it has another by now.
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

    /// Changes the properties of a note, as `edit_text` does its text. Only the lines of the properties that
    /// change are touched. `Invalid`, with the reason, when they cannot be edited safely.
    pub fn edit_properties(
        &self,
        note: &VaultPath,
        edit: impl FnMut(&mut Properties) -> Result<(), LibraryError>,
    ) -> Result<bool, LibraryError> {
        self.edit_text(note, with_properties(edit))
    }
}

/// An edit of properties as an edit of the text that holds them.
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
