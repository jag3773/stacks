//! What the user reads elsewhere: the annotations of a source's PDF, after the user's own command, and the files of
//! the tablet folder.

use std::{collections::BTreeMap, sync::PoisonError};

use library::{
    extract::{ExtractSummary, extract},
    library::{Kept, Library},
    pdf::PdfReader,
    roundtrip::{FileStat, TabletHost, run_pre_extraction, sha256},
    traits::LibraryError,
};
use logic::path::VaultPath;

use crate::{Pdfium, Shelf};

/// What an extraction came to, and why the command that comes before it did nothing, if it failed.
#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    pub summary: ExtractSummary,
    pub trouble: Option<String>,
}

impl Shelf {
    /// `extract`, after the command of the settings if there is one and `run_command` allows it: the settings come
    /// with the vault, so the user is asked before a command runs. The PDF it gives takes the place of the vault's,
    /// unless that one changed meanwhile. When it fails, the PDF is read as it is.
    pub async fn extract_asked(&self, note: &VaultPath, run_command: bool) -> Result<Extracted, LibraryError> {
        let settings = self.library.settings();
        let command = settings.pre_extraction_command.trim();
        let Some(pdf) = self.library.pdf_of(note).filter(|_| run_command && !command.is_empty()) else {
            return Ok(Extracted { summary: self.extract(note)?, trouble: None });
        };
        self.extract_through(command, note, &pdf, &self.library, None).await
    }

    /// Runs `command` on the PDF of a note, puts what it gives in its place, and writes its annotations in the note.
    /// The note is edited through `library`, and the way back for the PDF is kept in `kept`.
    pub(crate) async fn extract_through(
        &self,
        command: &str,
        note: &VaultPath,
        pdf: &VaultPath,
        library: &Library,
        kept: Option<&Kept>,
    ) -> Result<Extracted, LibraryError> {
        let extract_as_is = || extract(library, &Pdfium, note, None);
        let ours = self.library.vault().read_bytes(pdf)?;
        let made = run_pre_extraction(&self.computer, command, &ours, pdf.name()).await.and_then(|made| {
            let read = Pdfium.annotations(&made).map_err(|e| e.into_library_error(pdf.name()));
            read.map(|_| made)
        });
        let made = match made {
            Ok(made) => made,
            Err(LibraryError::Cancelled) => return Err(LibraryError::Cancelled),
            Err(e) => return Ok(Extracted { summary: extract_as_is()?, trouble: Some(e.to_string()) }),
        };
        if made != ours {
            let turn = self.library.exclusive().await?;
            // Before the write: a watcher may see it at once.
            self.made.lock().unwrap_or_else(PoisonError::into_inner).insert(pdf.clone(), sha256(&made));
            turn.replace_file(pdf, &ours, &made, kept)?;
        }
        Ok(Extracted { summary: extract(library, &Pdfium, note, Some(&made))?, trouble: None })
    }

    /// The PDF is as the library left it, after a command or a return from the tablet: its annotations are in the
    /// note already. For a watcher, which cannot tell who wrote a file.
    pub fn is_ours(&self, pdf: &VaultPath) -> bool {
        let Ok(bytes) = self.library.vault().read_bytes(pdf) else { return false };
        let hash = sha256(&bytes);
        let made = self.made.lock().unwrap_or_else(PoisonError::into_inner).get(pdf) == Some(&hash);
        let mut returned = self.library.settings().tablet_sent.values().cloned().collect::<Vec<_>>();
        returned.retain(|sent| sent.attachment == pdf.as_str() && sent.returned_at.is_some());
        made || returned.iter().any(|sent| sent.vault_hash == hash)
    }

    /// The PDFs of the tablet folder, by name. `None` without a folder, or when it cannot be reached.
    pub fn tablet_files(&self) -> Option<BTreeMap<String, FileStat>> {
        let settings = self.library.settings();
        let folder = settings.tablet_folder.trim();
        let names = Some(folder).filter(|folder| !folder.is_empty()).and_then(|dir| self.computer.list(dir).ok())?;
        let pdfs = names.into_iter().filter(|name| name.to_lowercase().ends_with(".pdf"));
        Some(
            pdfs.filter_map(|name| Some((name.clone(), self.computer.stat(&self.computer.join(folder, &name))?)))
                .collect(),
        )
    }
}
