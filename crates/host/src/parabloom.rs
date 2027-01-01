//! Parabloom, a program of its own that expands the highlights of a PDF to whole paragraphs. It is not part of the app
//! (it links MuPDF, under the AGPL): it is found on this computer, or the user is told how to install it.

use std::path::PathBuf;

use library::traits::{LibraryError, LibraryError::Invalid};
use logic::{lang::tr, path::VaultPath};
use platform::shell;

use crate::{Extracted, Series, Shelf};

const PROGRAM: &str = "parabloom";

impl Shelf {
    /// Where Parabloom is on this computer. One that is in the vault is passed over: a vault comes from elsewhere, and
    /// what it holds is not run without being asked for. Not so when the vault is the home folder, or holds it: the
    /// programs of the user are in it.
    pub fn parabloom(&self) -> Option<PathBuf> {
        let vault = self.index().vault();
        let home = platform::config::holds_home(vault.root());
        shell::programs(PROGRAM).find(|program| {
            let real = std::fs::canonicalize(program);
            let apart =
                real.is_ok_and(|real| !real.starts_with(vault.real_root())) && !program.starts_with(vault.root());
            home || apart
        })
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
        // A note that cannot be written is refused before the PDF is.
        self.library.read_properties(note)?;
        let command = format!("{} {{in}} {{out}}", shell::quote(&program.to_string_lossy()));
        self.extract_through(&command, note, &pdf, &series.library, Some(&series.kept)).await
    }
}
