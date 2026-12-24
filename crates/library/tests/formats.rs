//! The formats the inbox files, ported from the plugin's `formats.test.ts`. The tests of the file
//! readers come with the readers.

use library::{
    formats::{FileInfo, InboxFormat, identifiers_of, inbox_format},
    identifiers::{Identifier, IdentifierKind::*},
};

#[test]
fn extensions_ebooks_kobos_kepub_too_kindle_files_and_documents_in_any_case() {
    assert_eq!(inbox_format("epub"), Some(InboxFormat::Epub));
    assert_eq!(inbox_format("KEPUB"), Some(InboxFormat::Epub));
    for ext in ["mobi", "azw", "azw3", "prc"] {
        assert_eq!(inbox_format(ext), Some(InboxFormat::Mobi), "{ext}");
    }
    assert_eq!(inbox_format("docx"), Some(InboxFormat::Docx));
    assert_eq!(inbox_format("odt"), Some(InboxFormat::Odt));
    assert_eq!(inbox_format("pdf"), Some(InboxFormat::Pdf));
    for ext in ["kfx", "doc", "md", "zip", ""] {
        assert_eq!(inbox_format(ext), None, "{ext}");
    }
}

#[test]
fn a_file_is_looked_up_by_its_own_identifiers_then_by_its_text() {
    let isbn = Identifier::new(Isbn, "9780306406157");
    let doi = Identifier::new(Doi, "10.1234/e2e.water");
    let info = |text: &str| FileInfo { identifiers: vec![isbn.clone()], text: text.into(), ..FileInfo::default() };
    let own = vec![isbn.clone()];
    assert_eq!(identifiers_of(&info("see 10.1234/e2e.water.")), [isbn.clone(), doi]);
    assert_eq!(identifiers_of(&info("ISBN 978-0-306-40615-7")), own, "named once");
    assert_eq!(identifiers_of(&info("")), own);
}
