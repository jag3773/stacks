use library::traits::{LibraryError, LibraryError::Invalid};
use logic::{lang::tr, path::VaultPath};
use platform::{companion, shell};

use crate::{Extracted, Series, Shelf};

impl Shelf {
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
            return Ok(Extracted { summary: self.extract(note)?, trouble: None });
        };
        self.library.read_properties(note)?;
        let command = format!("{} {{in}} {{out}}", shell::quote(&program.to_string_lossy()));
        self.extract_through(&command, note, &pdf, &series.library, Some(&series.kept)).await
    }
}
