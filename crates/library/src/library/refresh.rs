use logic::path::VaultPath;

use super::Library;
use crate::{
    manual::{FieldChange, compare_properties},
    metadata::types::ReferenceData,
    properties::PropertyKey::{self, *},
    traits::LibraryError,
};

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
    pub fn refresh_changes(&self, note: &VaultPath, data: &ReferenceData) -> Vec<FieldChange> {
        let settings = self.settings();
        let fields: Vec<_> = REFRESH_FIELDS.iter().map(|key| (settings.prop(*key), key.shown())).collect();
        compare_properties(&self.properties(note), &self.properties_for(data, "", None), &fields)
    }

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
