//! The readers of ebooks and documents, ported from the plugin's `formats.test.ts`. The fixtures are made
//! by real tools: pandoc's EPUB 3, EPUB 2 and Word, LibreOffice's OpenDocument, and a Kindle file laid
//! out as the MobileRead wiki says.

use std::io::{Cursor, Write};

use library::{
    formats::*,
    identifiers::{Identifier, IdentifierKind},
    traits::LibraryError,
};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/formats/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn isbn(value: &str) -> [Identifier; 1] {
    [Identifier::new(IdentifierKind::Isbn, value)]
}

fn doi(value: &str) -> [Identifier; 1] {
    [Identifier::new(IdentifierKind::Doi, value)]
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// What the user is told, in English.
fn refusal(read: impl Fn() -> Result<FileInfo, LibraryError>) -> String {
    match logic::lang::in_english(read) {
        Err(LibraryError::Invalid(why)) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn epub_3_gives_its_metadata_without_the_translator_among_the_authors() {
    let info = read_epub(&fixture("orchard.epub")).unwrap();
    assert_eq!(info.identifiers, isbn("9780306406157"));
    assert_eq!(info.title.as_deref(), Some("The Quiet Orchard"));
    assert_eq!(info.authors, ["Miriam Okafor", "Tomás Reyes"]);
    assert_eq!(info.publisher.as_deref(), Some("Fieldstone Press"));
    assert_eq!(info.date.as_deref(), Some("2019-04-02"));
    assert_eq!(info.language.as_deref(), Some("en-GB"));
    assert_eq!(info.description.as_deref(), Some("A field guide to orchards & the people who keep them."));
    assert!(info.book && info.text.contains("Apples first."));
}

#[test]
fn epub_2_without_an_isbn_in_its_metadata_gives_the_one_of_its_copyright_page() {
    let info = read_epub(&fixture("salt-roads.epub")).unwrap();
    assert_eq!(info.identifiers, [], "a UUID is nothing to look up");
    assert_eq!(info.authors, ["Idris Halloran"]);
    assert_eq!(info.date.as_deref(), Some("2011"));
    assert_eq!(identifiers_of(&info), isbn("9781566199094"));
}

#[test]
fn a_kindle_book_gives_its_metadata() {
    let bytes = fixture("harbour-lights.azw3");
    assert!(mobi_complete(&bytes));
    let info = read_mobi(&bytes).unwrap();
    assert_eq!(info.identifiers, isbn("9781841953021"));
    assert_eq!(info.title.as_deref(), Some("Harbour Lights"));
    assert_eq!(info.authors, ["Søren Ní Bhriain", "Ada Quist"]);
    assert_eq!(info.publisher.as_deref(), Some("Tidewater & Sons"));
    assert_eq!(info.date.as_deref(), Some("2015-09-30"));
    assert_eq!(info.language.as_deref(), Some("en"));
    assert_eq!(info.description.as_deref(), Some("Stories from a working harbour."));
    assert!(info.book);
}

#[test]
fn a_kindle_book_still_being_copied_is_incomplete_and_not_read() {
    let bytes = fixture("harbour-lights.azw3");
    assert!(!mobi_complete(&bytes[..bytes.len() - 70]), "the last record is cut off");
    assert!(!mobi_complete(&bytes[..60]) && !mobi_complete(&[]));
    assert!(!mobi_complete(format!("{:>68}", "TEXtREAd").as_bytes()), "a PalmDOC book has no metadata");
    assert!(read_mobi(&bytes[..100]).is_err());
}

#[test]
fn a_kindle_book_cut_or_damaged_anywhere_is_never_a_panic() {
    let whole = fixture("harbour-lights.azw3");
    for at in 0..whole.len().min(1200) {
        let mut bytes = whole.clone();
        bytes[at] = 0xff;
        let _ = read_mobi(&bytes);
        bytes[at..].fill(0xff);
        let _ = read_mobi(&bytes);
        let _ = read_mobi(&whole[..at]);
    }
}

#[test]
fn word_gives_its_title_both_authors_and_the_doi_in_its_text() {
    let info = read_docx(&fixture("water-report.docx")).unwrap();
    assert_eq!(info.title.as_deref(), Some("Water Points in the Upper Valley"));
    assert_eq!(info.authors, ["Grace Mbeki", "Lukas Brandt"]);
    assert!(!info.book);
    assert_eq!(identifiers_of(&info), doi("10.1234/e2e.water"));
}

#[test]
fn opendocument_gives_its_first_creator_and_the_doi_in_its_text() {
    let info = read_odt(&fixture("water-report.odt")).unwrap();
    assert_eq!(info.title.as_deref(), Some("Water Points in the Upper Valley"));
    assert_eq!(info.authors, ["Grace Mbeki", "Lukas Brandt"]);
    assert_eq!(identifiers_of(&info), doi("10.1234/e2e.water"));
}

#[test]
fn a_file_that_is_not_what_its_extension_says_is_an_error() {
    let (epub, docx) = (fixture("orchard.epub"), fixture("water-report.docx"));
    for (format, bytes, why) in [
        (InboxFormat::Epub, &docx, "not an EPUB"),
        (InboxFormat::Docx, &epub, "not a Word document"),
        (InboxFormat::Odt, &epub, "not an OpenDocument text"),
        (InboxFormat::Mobi, &epub, "not a Kindle book"),
        (InboxFormat::Pdf, &epub, "a PDF is read elsewhere"),
    ] {
        let said = refusal(|| read_file(format, bytes));
        assert!(said.starts_with(why), "{said}");
    }
}

#[test]
fn an_archive_is_complete_only_with_its_list_of_entries() {
    let bytes = fixture("water-report.docx");
    assert!(zip_complete(&bytes) && file_complete(InboxFormat::Docx, &bytes));
    for cut in [0, 10, 100, bytes.len() / 2, bytes.len() - 30, bytes.len() - 1] {
        assert!(!zip_complete(&bytes[..cut]), "cut at {cut}");
    }
    // Half of an archive that holds a whole one.
    let mut inner = b"PK\x03\x04 the start of a longer archive, whose own list has not arrived ".to_vec();
    inner.extend(&bytes);
    assert!(!zip_complete(&inner));
    assert!(read_docx(&inner).is_err());
    assert!(!file_complete(InboxFormat::Mobi, &bytes) && !file_complete(InboxFormat::Pdf, &bytes));
}

#[test]
fn a_zip_bomb_is_an_error() {
    let bomb = archive(&[("word/document.xml", &vec![b'a'; MAX_ENTRY_BYTES + 1])]);
    assert!(bomb.len() < 100_000);
    let said = refusal(|| read_docx(&bomb));
    assert_eq!(said, "word/document.xml: cannot be read (too large)");
    // One that lies about its size, in its header and in the list.
    let mut liar = bomb;
    let size = (MAX_ENTRY_BYTES as u32 + 1).to_le_bytes();
    while let Some(at) = liar.windows(4).position(|w| w == size) {
        liar[at..at + 4].copy_from_slice(&10u32.to_le_bytes());
    }
    assert!(zip_complete(&liar) && read_docx(&liar).is_err());
}

#[test]
fn a_corrupt_archive_is_an_error_not_a_panic() {
    let bytes = fixture("water-report.docx");
    assert_eq!(refusal(|| read_docx(&bytes[..bytes.len() / 2])), "the file is damaged or incomplete");
    assert!(read_epub(b"").is_err() && read_odt(b"PK").is_err());
    let mut broken = archive(&[("word/document.xml", &[b"<w:p>some text</w:p>".as_slice(); 40].concat())]);
    broken[60] ^= 0xff;
    assert!(read_docx(&broken).is_err());
    for at in (0..bytes.len()).step_by(37) {
        let mut damaged = bytes.clone();
        damaged[at] ^= 0x55;
        let _ = read_docx(&damaged);
    }
}

#[test]
fn a_missing_part_is_an_error_and_missing_properties_are_not() {
    assert_eq!(refusal(|| read_docx(&archive(&[("x", b"y")]))), "not a Word document");
    let container = br#"<container><rootfile full-path="OPS/book.opf"/></container>"#;
    let headless = archive(&[("META-INF/container.xml", container)]);
    assert!(refusal(|| read_epub(&headless)).starts_with("not an EPUB"));
    let bare = read_docx(&archive(&[("WORD/Document.xml", b"\xef\xbb\xbf<w:p>Hi</w:p>")])).unwrap();
    assert_eq!((bare.text.as_str(), bare.title), ("Hi", None), "a name in another case is found");
}

#[test]
fn an_epub_s_pages_are_the_first_and_the_last_without_those_that_are_encrypted_or_missing() {
    let pages: Vec<String> = (0..20).map(|i| format!("OPS/t%C3%A9xt/{i}.xhtml")).collect();
    let item = |i: usize| {
        format!(r#"<item id="p{i}" href="t%C3%A9xt/../t%C3%A9xt/{i}.xhtml#top" media-type="application/xhtml+xml"/>"#)
    };
    let items: String = (0..20).map(item).collect();
    let order: String = (0..20).map(|i| format!("<itemref idref='p{i}'/>")).collect();
    let package = format!(
        "<package><metadata><dc:title>T</dc:title><dc:date opf:event='creation'>2001</dc:date>\
         <dc:date opf:event='publication'>2003</dc:date></metadata>{items}{order}</package>"
    );
    let encryption = format!(r#"<CipherReference URI="{}"/>"#, pages[3]);
    let texts: Vec<_> = (0..20).map(|i| format!("<style>x</style><p>page {i}.</p>")).collect();
    let names: Vec<_> = (0..20).map(|i| format!("OPS/téxt/{i}.xhtml")).collect();
    let mut entries = vec![
        ("META-INF/container.xml", br#"<rootfile full-path="OPS/book.opf"/>"#.as_slice()),
        ("META-INF/encryption.xml", encryption.as_bytes()),
        ("OPS/book.opf", package.as_bytes()),
    ];
    entries.extend((0..20).filter(|i| *i != 5).map(|i| (names[i].as_str(), texts[i].as_bytes())));
    let info = read_epub(&archive(&entries)).unwrap();
    let wanted: String = [0, 1, 2, 4, 6, 7, 8, 9, 17, 18, 19].map(|i| format!("page {i}.\n")).concat();
    assert_eq!((info.text, info.date.as_deref()), (wanted, Some("2003")));
}

#[test]
fn markup_becomes_text() {
    assert_eq!(decode_xml("A &amp; B &#233; &#x2014; &unknown;"), "A & B é — &unknown;");
    assert_eq!(decode_xml("&#0; &#xd800; &#99999999999;"), "&#0; \u{fffd} &#99999999999;");
    assert_eq!(markup_text("<p>One</p><p>Two&nbsp;<b>bold</b></p><script>x()</script>"), "One\nTwo bold");
    let word = r#"<w:p><w:r><w:t>ISBN</w:t></w:r><w:r><w:t xml:space="preserve"> 978-1</w:t></w:r></w:p>"#;
    assert_eq!(markup_text(word), "ISBN 978-1");
}

#[test]
fn hostile_markup_takes_no_more_than_its_length() {
    let start = std::time::Instant::now();
    for piece in ["<script>", "<dc:title>", "<", "</p", "<a b=\"", "&#", "<!--"] {
        let text = piece.repeat(200_000);
        let package = format!("<metadata>{text}</metadata>");
        let container = br#"<rootfile full-path="a.opf"/>"#;
        let _ = read_epub(&archive(&[("META-INF/container.xml", container), ("a.opf", package.as_bytes())]));
        let _ = markup_text(&text);
    }
    assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
}
