#![allow(clippy::disallowed_methods)]

use std::sync::atomic::AtomicBool;

use host::{CaughtUp, Pdfium, VaultIndex, catch_up_documents, find_in_documents, unsearched};
use library::pdf::{PdfReadError, PdfReader};
use logic::{
    documents::{Page, Wanted},
    search::FindOptions,
};
use platform::scratch::TempDir;
use store::index::documents::{Documents, Reading};

#[test]
fn a_missing_pdfium_is_said_and_nothing_stops() {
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
    let (root, cache) = (TempDir::new("no-pdfium"), TempDir::new("no-pdfium-cache"));
    std::fs::write(root.join("a.pdf"), "%PDF-1.7").unwrap();
    let index = VaultIndex::open_in(&root, &cache).unwrap();
    index.catch_up().unwrap();
    assert_eq!(catch_up_documents(&index, &mut |_, _| true).unwrap(), CaughtUp::Whole { changed: false });
    let left = unsearched(&index, &|_| true).unwrap();
    assert!(left.no_pdfium && left.waiting == 1 && left.refused() == 0, "{left:?}");

    let place = || Documents::open(&index.read(|index| index.file().to_path_buf())).unwrap();
    let file = index.read(|index| index.files()).remove(0);
    let content = place().place(&file, "Pdf of before").unwrap();
    place().add(content.id, &[Page { number: Some(1), text: "the keeper".into() }]).unwrap();
    place().finish(content.id, Reading::Read).unwrap();
    let found = || {
        let wanted = Wanted::new("keeper", FindOptions::default()).unwrap();
        find_in_documents(&index, &wanted, &|_| true, &AtomicBool::new(false)).unwrap().len()
    };
    assert_eq!(catch_up_documents(&index, &mut |_, _| true).unwrap(), CaughtUp::Whole { changed: false });
    assert_eq!((found(), unsearched(&index, &|_| true).unwrap().waiting), (1, 0));
    std::fs::write(root.join("a.pdf"), "%PDF-1.7 of after").unwrap();
    index.catch_up().unwrap();
    for changed in [true, false] {
        assert_eq!(catch_up_documents(&index, &mut |_, _| true).unwrap(), CaughtUp::Whole { changed });
        let left = unsearched(&index, &|_| true).unwrap();
        assert_eq!((found(), left.waiting, left.no_pdfium), (0, 1, true));
    }
    let again = place().place(&file, "Pdf of before").unwrap();
    assert_eq!((again.id, again.reading), (content.id, Reading::Read), "what was read is kept");
}
