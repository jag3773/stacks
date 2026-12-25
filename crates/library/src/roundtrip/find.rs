//! Which attachment of the vault a file of the tablet folder is.

use logic::{lang::tr, path::VaultPath};

use super::{FileStat, RoundTrip, sha256};
use crate::{settings::SentRecord, traits::LibraryError};

/// A PDF of the vault and its note.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Target {
    pub pdf: VaultPath,
    pub note: VaultPath,
}

impl RoundTrip<'_> {
    fn file(&self, path: &str) -> Option<VaultPath> {
        VaultPath::new(path).ok().filter(|path| !path.is_root() && self.library.vault().exists(path))
    }

    /// The attachment a record is about, even if it was renamed while the program was closed.
    pub(super) fn target_of(&self, rec: &SentRecord) -> Result<Option<Target>, LibraryError> {
        let note = self.file(&rec.note);
        if let Some(pdf) = self.file(&rec.attachment) {
            return match note {
                Some(note) => Ok(Some(Target { pdf, note })),
                None => self.with_note(pdf),
            };
        }
        if let Some(note) = note
            && let Some(pdf) = self.library.pdf_of(&note)
        {
            return Ok(Some(Target { pdf, note }));
        }
        for pdf in self.filed_pdfs()? {
            // One that cannot be read is not known to be it.
            if self.library.vault().read_bytes(&pdf).is_ok_and(|bytes| sha256(&bytes) == rec.vault_hash) {
                return self.with_note(pdf);
            }
        }
        Ok(None)
    }

    /// For a file that no record knows: the one attachment of the same name that it is a whole copy of. A
    /// program killed between sending a file and writing it down leaves that; without a record, what is
    /// then read on the tablet would never come back.
    pub(super) fn sent_unrecorded(&self, name: &str, path: &str) -> Result<Option<Target>, LibraryError> {
        let mut named = self.filed_pdfs()?;
        named.retain(|pdf| pdf.name() == name);
        if named.is_empty() {
            return Ok(None);
        }
        let sent = self.host.read_file(path)?;
        named.retain(|pdf| self.library.vault().read_bytes(pdf).is_ok_and(|bytes| bytes == sent));
        match <[VaultPath; 1]>::try_from(named) {
            Ok([pdf]) => self.with_note(pdf),
            // Nothing says which of several was sent.
            Err(_) => Ok(None),
        }
    }

    /// For a file Stacks did not send: the one attachment of the same name, if the file is newer and the user
    /// wants those too.
    pub(super) fn adopt(&self, name: &str, stat: FileStat) -> Result<Option<Target>, LibraryError> {
        if !self.library.settings().tablet_adopt_unknown {
            return Ok(None);
        }
        let mut named = self.filed_pdfs()?;
        named.retain(|pdf| pdf.name() == name);
        let newer = |pdf: &VaultPath| self.library.vault().modified_ms(pdf).is_some_and(|ours| stat.mtime_ms > ours);
        if !named.iter().any(newer) {
            return Ok(None);
        }
        if named.len() > 1 {
            // Nothing says which source was read.
            let why = tr(
                "was not brought back: several PDFs of the vault have this name.",
                "n'a pas été rapporté : plusieurs PDF du coffre portent ce nom.",
            );
            self.ui.notice(&format!("{name} {why}"));
            return Ok(None);
        }
        named.pop().map_or(Ok(None), |pdf| self.with_note(pdf))
    }

    /// The PDFs of the attachments folder.
    fn filed_pdfs(&self) -> Result<Vec<VaultPath>, LibraryError> {
        let settings = self.library.settings();
        let mut files = self.library.vault().list(&crate::library::folder_of(&settings.attachments_folder)?)?;
        files.retain(|file| file.extension() == "pdf");
        Ok(files)
    }

    /// A PDF with the note it belongs to: one whose PDF it is, else one that links to it.
    fn with_note(&self, pdf: VaultPath) -> Result<Option<Target>, LibraryError> {
        let mut notes = self.library.reference_files()?;
        notes.retain(|note| self.library.attachment_files(note).contains(&pdf));
        let own = notes.iter().position(|note| self.library.pdf_of(note).as_ref() == Some(&pdf));
        Ok(notes.into_iter().nth(own.unwrap_or(0)).map(|note| Target { pdf, note }))
    }
}
