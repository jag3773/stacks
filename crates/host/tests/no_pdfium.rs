//! A computer without PDFium. Alone in its program: PDFium is loaded once for a whole process.

#![allow(clippy::disallowed_methods)]

use host::{CaughtUp, Pdfium, VaultIndex, catch_up_documents, unsearched};
use library::pdf::{PdfReadError, PdfReader};
use platform::scratch::TempDir;

#[test]
fn a_missing_pdfium_is_said_and_nothing_stops() {
    // A developer has one through this variable: the test then runs again without it.
    if std::env::var_os("STACKS_PDFIUM").is_some() {
        let run =
            std::process::Command::new(std::env::current_exe().unwrap()).env_remove("STACKS_PDFIUM").output().unwrap();
        return assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stdout));
    }
    for read in [Pdfium.annotations(b"%PDF-1.7").map(drop), Pdfium.opening(b"%PDF-1.7", 1).map(drop)] {
        match read {
            Err(PdfReadError::Unreadable(why)) => assert!(why.contains("PDFium"), "{why}"),
            other => panic!("{other:?}"),
        }
    }
    // The search of the vault says it too, and holds it against no PDF: it is read once PDFium is there.
    let (root, cache) = (TempDir::new("no-pdfium"), TempDir::new("no-pdfium-cache"));
    std::fs::write(root.join("a.pdf"), "%PDF-1.7").unwrap();
    let index = VaultIndex::open_in(&root, &cache).unwrap();
    index.catch_up().unwrap();
    assert_eq!(catch_up_documents(&index, &mut |_, _| true).unwrap(), CaughtUp::Whole { changed: false });
    let left = unsearched(&index, &|_| true).unwrap();
    assert!(left.no_pdfium && left.waiting == 1 && left.refused() == 0, "{left:?}");
}
