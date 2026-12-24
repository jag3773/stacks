//! Making a source from a file.

use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, KeyInputs, Library, after, folder_of};
use crate::{js::re, metadata::types::ReferenceData, traits::LibraryError};

/// A source just made, and where its file went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filed {
    pub note: VaultPath,
    pub file: VaultPath,
}

impl Library {
    /// The file belongs to a reference. Notes the index does not know yet are read. A link that leads to
    /// `twin`, a file of the inbox with the same name and bytes, was made for the file before `twin` came.
    fn is_attached(&self, file: &VaultPath, twin: &VaultPath) -> Result<bool, LibraryError> {
        let has = |note: &VaultPath| {
            let mut p = self.properties(note);
            if p.as_slice().is_empty() {
                p = self.read_properties(note).unwrap_or_default();
            }
            self.attachment_values(&p)
                .iter()
                .any(|v| self.resolve_link(v, note).is_some_and(|f| f == *file || f == *twin))
        };
        Ok(self.reference_files()?.iter().any(has))
    }
}

impl Exclusive<'_> {
    /// Makes the note of a source and files its file. When the file cannot be filed, there is no note.
    pub fn create_with_file(
        &self,
        data: &ReferenceData,
        status: &str,
        file: &VaultPath,
    ) -> Result<Filed, LibraryError> {
        let note = self.create(data, status)?;
        let e = match self.attach(&note, file, &data.into()) {
            Ok(file) => return Ok(Filed { note, file }),
            Err(e) => e,
        };
        let not_moved = self.vault().exists(file) || e == LibraryError::NotFound(file.clone());
        if not_moved && self.vault().trash(&note).is_ok() {
            return Err(e);
        }
        let done = tr("The reference was made:", "La référence a été créée :");
        Err(after(&format!("{done} {note}."), e))
    }

    /// A file with the same bytes that belongs to a reference and has the name this one would get. The
    /// source has no identifier to recognise it by, so this is how one filed on another device, before the
    /// inbox was emptied here, is known.
    pub fn filed_copy(&self, file: &VaultPath, data: &ReferenceData) -> Result<Option<VaultPath>, LibraryError> {
        let settings = self.settings();
        let inputs = KeyInputs::from(data);
        let name = self.format_name(&settings.attachment_filename_format, &self.plain_citekey(&inputs)?, &inputs);
        let name = folder_of(&name)?.fold_key();
        // The letter of a key in use, then the number of a name in use.
        let like = |c: &VaultPath| {
            let stem = VaultPath::new(c.stem()).map(|s| s.fold_key()).unwrap_or_default();
            stem.strip_prefix(&name).is_some_and(|rest| re!(r"^[a-z]{0,2}( \d+)?$").is_match(rest))
        };
        let mut others = self.vault().list(&folder_of(&settings.attachments_folder)?)?;
        others.retain(|c| c.extension() == file.extension() && c.fold_key() != file.fold_key() && like(c));
        if others.is_empty() {
            return Ok(None);
        }
        let bytes = self.vault().read_bytes(file)?;
        for other in others {
            if self.vault().read_bytes(&other).is_ok_and(|b| b == bytes) && self.is_attached(&other, file)? {
                return Ok(Some(other));
            }
        }
        Ok(None)
    }
}
