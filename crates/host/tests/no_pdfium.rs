//! A computer without PDFium. Alone in its program: PDFium is loaded once for a whole process.

use host::Pdfium;
use library::pdf::{PdfReadError, PdfReader};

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
}
