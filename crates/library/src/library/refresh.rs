//! What a fresh lookup would change on a note, and writing what the user chose of it.

use logic::path::VaultPath;

use super::Library;
use crate::{
    manual::{FieldChange, compare_properties},
    metadata::types::ReferenceData,
    properties::PropertyKey::{self, *},
    traits::LibraryError,
};

/// The bibliographic fields: nothing of the user's own workflow.
const REFRESH_FIELDS: &[PropertyKey] = &[
    Type,
    Title,
    Authors,
    Editors,
    Translators,
    Contributors,
    Year,
    Published,
    Publisher,
    Place,
    Journal,
    Volume,
    Issue,
    Pages,
    Edition,
    Series,
    Isbn,
    Issn,
    Doi,
    Url,
    Accessed,
    Language,
    Abstract,
];

impl Library {
    /// What a lookup would change, field by field. Never the citekey, the status, the files or the day added.
    pub fn refresh_changes(&self, note: &VaultPath, data: &ReferenceData) -> Vec<FieldChange> {
        let settings = self.settings();
        let fields: Vec<_> = REFRESH_FIELDS.iter().map(|key| (settings.prop(*key), key.shown())).collect();
        compare_properties(&self.properties(note), &self.properties_for(data, "", None), &fields)
    }

    /// Writes the changes chosen. `Changed`, and nothing is written, when one of the values shown to the
    /// user is no longer the note's.
    pub fn apply_changes(&self, note: &VaultPath, changes: &[FieldChange]) -> Result<bool, LibraryError> {
        if changes.is_empty() {
            return Ok(false);
        }
        self.edit_properties(note, |p| {
            if changes.iter().any(|c| *p.get(&c.property) != c.current) {
                return Err(LibraryError::Changed(note.clone()));
            }
            changes.iter().for_each(|c| p.set(&c.property, c.proposed.clone()));
            Ok(())
        })
    }
}
