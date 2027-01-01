//! Parabloom, a program of its own that comes with the app and expands the highlights of a PDF to whole paragraphs.

use library::traits::{LibraryError, LibraryError::Invalid};
use logic::{lang::tr, path::VaultPath};
use platform::{companion, shell};

use crate::{Extracted, Series, Shelf};

impl Shelf {
    /// Has Parabloom expand the highlights of a source's PDF, in the PDF itself, then writes them in the note. Both can
    /// be taken back with `series`. `trouble` says why Parabloom did nothing: the highlights are then read as they are.
    pub async fn expand_highlights(&self, note: &VaultPath, series: &Series) -> Result<Extracted, LibraryError> {
        let Some(program) = companion::parabloom() else {
            return Err(Invalid(
                tr(
                    "Parabloom, the part of Stacks that expands the highlights, is missing: install Stacks again",
                    "Parabloom, la partie de Stacks qui étend les surlignages, manque : réinstallez Stacks",
                )
                .into(),
            ));
        };
        let Some(pdf) = self.library.pdf_of(note) else {
            // Said as by an extraction.
            return Ok(Extracted { summary: self.extract(note)?, trouble: None });
        };
        // A note that cannot be written is refused before the PDF is.
        self.library.read_properties(note)?;
        let command = format!("{} {{in}} {{out}}", shell::quote(&program.to_string_lossy()));
        self.extract_through(&command, note, &pdf, &series.library, Some(&series.kept)).await
    }
}
