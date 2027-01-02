use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, KeyInputs, Library, Properties, after, folder_of, unlink};
use crate::{js::re, metadata::types::ReferenceData, properties::PropertyKey, text::as_text, traits::LibraryError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filed {
    pub note: VaultPath,
    pub file: VaultPath,
}

impl Library {
    fn known_properties(&self, note: &VaultPath) -> Properties {
        let p = self.properties(note);
        if p.as_slice().is_empty() { self.read_properties(note).unwrap_or_default() } else { p }
    }

    fn is_attached(&self, file: &VaultPath, twin: &VaultPath) -> Result<bool, LibraryError> {
        let has = |note: &VaultPath| {
            self.attachment_values(&self.known_properties(note))
                .iter()
                .any(|v| self.resolve_link(v, note).is_some_and(|f| f == *file || f == *twin))
        };
        Ok(self.reference_files()?.iter().any(has))
    }
}

impl Exclusive<'_> {
    pub fn create_with_file(
        &self,
        data: &ReferenceData,
        status: &str,
        file: &VaultPath,
    ) -> Result<Filed, LibraryError> {
        let (note, made) = self.create_with_text(data, status)?;
        let e = match self.attach(&note, file, &data.into()) {
            Ok(file) => return Ok(Filed { note, file }),
            Err(e) => e,
        };
        let gone = e == LibraryError::NotFound(file.clone());
        if gone || self.vault().exists(file) {
            match self.trash_unchanged(&note, &made) {
                Ok(()) => return Err(e),
                Err(LibraryError::Changed(_)) if gone => return Err(e),
                Err(_) => {}
            }
        }
        let done = tr("The reference was made:", "La référence a été créée :");
        Err(after(&format!("{done} {note}."), e))
    }

    pub fn note_without_file(
        &self,
        file: &VaultPath,
        data: &ReferenceData,
        status: &str,
    ) -> Result<Option<VaultPath>, LibraryError> {
        let folder = folder_of(&self.settings().attachments_folder)?;
        let is_made = |p: &Properties| {
            let citekey = as_text(p.get(&self.prop(PropertyKey::Citekey)));
            !citekey.is_empty()
                && self.properties_for(data, &citekey, Some(status)).iter().all(|(name, value)| p.get(name) == value)
        };
        let is_there = |v: &String, note: &VaultPath| {
            let target = unlink(v).split('#').next().unwrap_or_default();
            let named = target.rsplit('/').next().and_then(|name| folder.join(name).ok());
            let resolved = self.resolve_link(v, note);
            [resolved, named].into_iter().flatten().any(|f| f != *file && self.vault().exists(&f))
        };
        let is_it = |note: &VaultPath| {
            is_made(&self.known_properties(note))
                && self
                    .read_properties(note)
                    .is_ok_and(|p| is_made(&p) && !self.attachment_values(&p).iter().any(|v| is_there(v, note)))
        };
        Ok(self.reference_files()?.into_iter().find(is_it))
    }

    pub fn filed_copy(&self, file: &VaultPath, data: &ReferenceData) -> Result<Option<VaultPath>, LibraryError> {
        let settings = self.settings();
        let inputs = KeyInputs::from(data);
        let name = self.format_name(&settings.attachment_filename_format, &self.plain_citekey(&inputs)?, &inputs);
        let name = folder_of(&name)?.fold_key();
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
