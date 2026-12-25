//! Extraction from end to end: a PDF of the vault, read by PDFium, into its note.

mod common;
#[path = "../../pdf/tests/common/mod.rs"]
mod made;
mod pdfium_reader;

use std::sync::Arc;

use common::{FixedClock, MemoryVault, path};
use library::{
    extract::extract,
    library::{Library, VaultLinks},
    settings::Settings,
};
use made::{Annot, Options, PageOf, annot, build_pdf, line_quad, pdfium, text};
use pdfium_reader::Pdfium;

#[test]
fn a_pdf_of_the_vault_is_extracted_into_its_note_and_nothing_new_changes_nothing() {
    if !pdfium() {
        return;
    }
    const NOTE: &str = "References/a.md";
    let vault = MemoryVault::with(&[(NOTE, "---\nattachments: [\"[[a.pdf]]\"]\n---\nMine.\n")]);
    let mark = Annot { quads: line_quad(96., 160., 700.), ..annot("Highlight", [96., 695., 160., 712.]) };
    let page = PageOf { text: vec![text(72., 700., "The quick brown fox jumps.")], annots: vec![mark] };
    vault.put("References/a.pdf", build_pdf(&[page], &Options::default()));
    let vault = Arc::new(vault);
    let links = Arc::new(VaultLinks::new(vault.clone()));
    let library = Library::new(vault.clone(), links, Arc::new(FixedClock::at(2026, 1, 31)), Settings::default());
    let go = || extract(&library, &Pdfium, &path(NOTE), None).unwrap();
    let first = go();
    assert_eq!((first.count, first.changed), (1, true));
    let note = vault.text(NOTE).unwrap();
    assert!(note.contains("highlights: 1\n") && note.contains("---\nMine.\n"), "{note}");
    assert!(note.contains("[[a.pdf#page=1|p. 1]]\n> quick brown\n"), "{note}");
    assert!(!go().changed);
    assert_eq!(vault.text(NOTE).unwrap(), note);
}
