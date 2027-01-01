//! Parabloom, a program of its own that expands the highlights of a PDF to whole paragraphs. It is not part of the app
//! (it links MuPDF, under the AGPL): it is found on this computer, or the user is told how to install it.

use std::path::PathBuf;

use library::traits::{LibraryError, LibraryError::Invalid};
use logic::{lang::tr, path::VaultPath};
use platform::shell;

use crate::{Extracted, Series, Shelf};

const PROGRAM: &str = "parabloom";

impl Shelf {
    /// Where Parabloom is on this computer. One that is in the vault does not count: a vault comes from elsewhere, and
    /// what it holds is not run without being asked for.
    pub fn parabloom(&self) -> Option<PathBuf> {
        let program = shell::program(PROGRAM)?;
        let real = std::fs::canonicalize(&program).ok()?;
        let vault = self.index().vault();
        (!real.starts_with(vault.real_root()) && !program.starts_with(vault.root())).then_some(program)
    }

    /// Has Parabloom expand the highlights of a source's PDF, in the PDF itself, then writes them in the note. Both can
    /// be taken back with `series`. `trouble` says why Parabloom did nothing: the highlights are then read as they are.
    pub async fn expand_highlights(&self, note: &VaultPath, series: &Series) -> Result<Extracted, LibraryError> {
        let Some(program) = self.parabloom() else {
            return Err(Invalid(
                tr(
                    "Parabloom, which expands the highlights, is not on this computer. Install it with “cargo install \
                     parabloom --locked”, or from github.com/jag3773/parabloom/releases, then try again.",
                    "Parabloom, qui étend les surlignages, n'est pas sur cet ordinateur. Installez-le avec « cargo install \
                     parabloom --locked », ou depuis github.com/jag3773/parabloom/releases, puis réessayez.",
                )
                .into(),
            ));
        };
        let Some(pdf) = self.library.pdf_of(note) else {
            // Said as by an extraction.
            return Ok(Extracted { summary: self.extract(note)?, trouble: None });
        };
        let command = format!("{} {{in}} {{out}}", shell::quote(&program.to_string_lossy()));
        self.extract_through(&command, note, &pdf, &series.library, Some(&series.kept)).await
    }
}
