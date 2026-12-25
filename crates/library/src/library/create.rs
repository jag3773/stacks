//! Making the note of a source.

use logic::path::VaultPath;

use super::{Exclusive, KeyInputs, Properties, Sought, edit::with_properties, folder_of, identity::Identity};
use crate::{metadata::types::ReferenceData, traits::LibraryError};

/// Where a source that was added is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added {
    New(VaultPath),
    /// The library had it.
    Existing(VaultPath),
}

impl Added {
    pub fn path(&self) -> &VaultPath {
        match self {
            Added::New(path) | Added::Existing(path) => path,
        }
    }
}

impl Exclusive<'_> {
    /// Makes the note of a source, unless the library has one with the same DOI, ISBN or URL.
    pub fn add(&self, data: &ReferenceData, status: &str) -> Result<Added, LibraryError> {
        match self.find_existing_on_disk(&Sought::from(data), None)? {
            Some(note) => Ok(Added::Existing(note)),
            None => self.create(data, status).map(Added::New),
        }
    }

    /// Makes the note of a source, in one write: a note without its properties never exists.
    pub fn create(&self, data: &ReferenceData, status: &str) -> Result<VaultPath, LibraryError> {
        self.create_with_text(data, status).map(|(note, _)| note)
    }

    /// `create`, with the text the note was given.
    pub(super) fn create_with_text(
        &self,
        data: &ReferenceData,
        status: &str,
    ) -> Result<(VaultPath, String), LibraryError> {
        let settings = self.settings();
        let inputs = KeyInputs::from(data);
        let citekey = self.make_citekey(&inputs, None)?;
        let properties = self.properties_for(data, &citekey, Some(status));
        // A template may bring properties of its own; what it fills stays.
        let mut fill = with_properties(|p| {
            p.fill(&properties, &Properties::default());
            Ok(())
        });
        let text = fill(&self.render_body(data, &citekey)?)?;
        let name = self.format_name(&settings.filename_format, &citekey, &inputs);
        self.assert_active()?;
        let note = self.create_free(&folder_of(&settings.references_folder)?, &name, "md", text.as_bytes())?;
        self.reserve(&note, &citekey, Identity::new(&Sought::from(data), &[]));
        Ok((note, text))
    }
}
