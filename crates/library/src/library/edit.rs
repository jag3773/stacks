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
            if self.vault().read(note)? == before {
                self.assert_active()?;
                self.vault().write(note, &after)?;
                return Ok(Some(Edited { before, after }));
            }
        }
        Err(LibraryError::Changed(note.clone()))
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
