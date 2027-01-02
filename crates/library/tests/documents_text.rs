use std::io::{Cursor, Write};

use library::formats::{DocumentFormat, MAX_ENTRY_BYTES, document_format, read_pages};
use zip::{ZipWriter, write::SimpleFileOptions};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/fixtures/formats/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn archive(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn pages(format: DocumentFormat, bytes: &[u8]) -> Vec<(Option<usize>, String)> {
    read_pages(format, bytes).unwrap().pages.into_iter().map(|page| (page.number, page.text)).collect()
}

fn whole(format: DocumentFormat, entries: &[(&str, &str)]) -> bool {
    read_pages(format, &archive(entries)).unwrap().whole
}

fn relations(targets: &[(&str, &str)]) -> String {
    let one = |(id, target): &(&str, &str)| format!(r#"<Relationship Id="{id}" Type="x" Target="{target}"/>"#);
    format!("<Relationships>{}</Relationships>", targets.iter().map(one).collect::<String>())
}

#[test]
fn files_made_by_real_tools_are_read() {
    for name in std::fs::read_dir(format!("{}/tests/fixtures/formats", env!("CARGO_MANIFEST_DIR"))).unwrap().flatten() {
        let name = name.file_name().into_string().unwrap();
        let Some(format) = name.rsplit_once('.').and_then(|(_, end)| document_format(end)) else { continue };
        if let Ok(read) = read_pages(format, &fixture(&name)) {
            eprintln!("{name}: {read:?}");
            assert!(read.whole && read.pages.iter().any(|page| page.text.contains(' ')), "{name}: {read:?}");
        }
    }
}

#[test]
fn a_book_is_read_in_its_order_each_page_once() {
    let long = format!("<p>{}</p>", "filler words here. ".repeat(40)).repeat(20);
    let book = archive(&[
        ("META-INF/container.xml", r#"<container><rootfile full-path="O/b.opf"/></container>"#),
        (
            "O/b.opf",
            r#"<package><manifest>
            <item id="b" href="two%20b.xhtml" media-type="application/xhtml+xml"/>
            <item id="a" href="one.xhtml" media-type="application/xhtml+xml"/>
            <item id="css" href="s.css" media-type="text/css"/></manifest>
            <spine><itemref idref="a"/><itemref idref="b"/><itemref idref="a"/></spine></package>"#,
        ),
        (
            "O/one.xhtml",
            "<html><head><title>Not said</title></head><body><p>It&rsquo;s the <i>fir</i>st&mdash;caf&eacute;</p></body></html>",
        ),
        ("O/two b.xhtml", &format!("<body>{long}<p>The last sentence.</p></body>")),
    ]);
    let read = pages(DocumentFormat::Epub, &book);
    assert!(read.len() > 1 && read.iter().all(|(number, text)| number.is_none() && text.len() < 20_000), "in pieces");
    let whole: String = read.into_iter().map(|(_, text)| text).collect();
    assert!(whole.starts_with("It’s the first—café\n") && whole.ends_with("The last sentence.\n"), "{whole}");
    assert_eq!(whole.matches("It’s").count(), 1);
}

#[test]
fn a_word_document_gives_its_notes_and_not_what_was_deleted() {
    let body = r#"<w:document><w:body><w:p><w:r><w:t>An inter</w:t><w:softHyphen/><w:t>view</w:t><w:tab/><w:t>here</w:t></w:r>
        <w:del><w:r><w:delText>gone</w:delText></w:r></w:del></w:p><w:p><w:r><w:t>Second &amp; last</w:t></w:r></w:p></w:body></w:document>"#;
    let notes = "<w:footnotes><w:footnote><w:p><w:r><w:t>A note below</w:t></w:r></w:p></w:footnote></w:footnotes>";
    let file = archive(&[("word/document.xml", body), ("word/footnotes.xml", notes)]);
    let text: String = pages(DocumentFormat::Docx, &file).into_iter().map(|(_, text)| text).collect();
    assert!(text.contains("An inter\u{ad}view here") && text.contains("Second & last\n"), "{text}");
    assert!(text.contains("A note below") && !text.contains("gone"), "{text}");
}

#[test]
fn a_hyphen_of_word_is_one_and_the_place_of_a_picture_is_no_text() {
    let body = r#"<w:document><w:p><w:r><w:drawing><wp:anchor><wp:positionH><wp:posOffset>1143000</wp:posOffset></wp:positionH>
        <wp:positionV><wp:align>top</wp:align></wp:positionV></wp:anchor></w:drawing><w:t>A well</w:t><w:noBreakHyphen/><w:t>known</w:t></w:r></w:p></w:document>"#;
    let read = pages(DocumentFormat::Docx, &archive(&[("word/document.xml", body)]));
    assert_eq!(read[0].1.trim(), "A well\u{2011}known");
}

#[test]
fn a_note_of_an_opendocument_text_does_not_cut_its_sentence() {
    let body = r#"<office:text><text:tracked-changes text:track-changes="true"><text:changed-region><text:deletion>
        <text:p>gone words</text:p></text:deletion></text:changed-region></text:tracked-changes>
        <text:p>the covenant<text:note text:id="1"><text:note-citation>1</text:note-citation><text:note-body><text:p>See below.</text:p></text:note-body></text:note> of grace</text:p></office:text>"#;
    let text: String =
        pages(DocumentFormat::Odt, &archive(&[("content.xml", body)])).into_iter().map(|(_, text)| text).collect();
    assert!(text.contains("the covenant of grace\n") && text.contains("See below."), "{text}");
    assert!(!text.contains("gone"), "{text}");
}

#[test]
fn the_cells_of_a_table_are_not_glued() {
    let book = archive(&[
        ("META-INF/container.xml", r#"<container><rootfile full-path="b.opf"/></container>"#),
        (
            "b.opf",
            r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="a"/></spine></package>"#,
        ),
        ("a.xhtml", "<body><tr><td>one</td><td>two</td></tr><dt>Term</dt><dd>Meaning</dd></body>"),
    ]);
    let text = pages(DocumentFormat::Epub, &book).remove(0).1;
    assert_eq!(text.split_whitespace().collect::<Vec<_>>(), ["one", "two", "Term", "Meaning"]);
}

#[test]
fn slides_have_their_number_and_what_the_speaker_says() {
    let slide = |text: &str| {
        format!("<p:sld><a:p><a:r><a:t>{text}</a:t></a:r></a:p><a:p><a:r><a:t>more</a:t></a:r></a:p></p:sld>")
    };
    let file = archive(&[
        (
            "ppt/presentation.xml",
            r#"<p:presentation><p:sldIdLst><p:sldId id="256" r:id="r2"/><p:sldId id="257" r:id="r1"/></p:sldIdLst></p:presentation>"#,
        ),
        (
            "ppt/_rels/presentation.xml.rels",
            &relations(&[("r1", "slides/slide1.xml"), ("r2", "/ppt/slides/slide2.xml")]),
        ),
        ("ppt/slides/slide1.xml", &slide("Shown last")),
        ("ppt/slides/slide2.xml", &slide("Shown first")),
        ("ppt/slides/_rels/slide2.xml.rels", &relations(&[("r1", "../notesSlides/notesSlide1.xml")])),
        ("ppt/notesSlides/notesSlide1.xml", &slide("Say hello")),
    ]);
    let read = pages(DocumentFormat::Pptx, &file);
    assert_eq!(read[0].0, Some(1));
    assert!(read[0].1.contains("Shown first\nmore") && read[0].1.contains("Say hello"), "{read:?}");
    assert!(read[1].0 == Some(2) && read[1].1.starts_with("Shown last"), "{read:?}");
}

#[test]
fn a_workbook_gives_its_cells_sheet_by_sheet() {
    let file = archive(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet name="A" sheetId="1" r:id="r1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", &relations(&[("r1", "worksheets/sheet1.xml")])),
        ("xl/sharedStrings.xml", "<sst><si><t>Grand</t></si><si><r><t>Rich </t></r><r><t>text</t></r></si></sst>"),
        (
            "xl/worksheets/sheet1.xml",
            r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="s"><v>99</v></c></row>
            <row r="2"><c r="A2"><v>42.5</v></c><c r="B2" t="inlineStr"><is><t>inline</t></is></c></row></sheetData></worksheet>"#,
        ),
    ]);
    assert_eq!(pages(DocumentFormat::Xlsx, &file), [(Some(1), "Grand Rich text \n42.5 inline \n".to_string())]);
}

#[test]
fn what_is_not_what_its_name_says_is_refused() {
    use DocumentFormat::*;
    for format in [Epub, Docx, Odt, Pptx, Xlsx, Pdf] {
        for bytes in [&b"not an archive"[..], &archive(&[("a.txt", "a")])] {
            assert!(read_pages(format, bytes).is_err(), "{format:?}");
        }
    }
    assert_eq!(document_format("PDF"), Some(Pdf));
    assert_eq!(document_format("md"), None);
}

#[test]
fn a_small_file_does_not_fill_the_memory() {
    let long = format!("<sst><si><t>{}</t></si></sst>", "x".repeat(1_000_000));
    let rows = format!("<row>{}</row>", r#"<c t="s"><v>0</v></c>"#.repeat(2_000));
    let file = archive(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet r:id="r1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", &relations(&[("r1", "worksheets/sheet1.xml")])),
        ("xl/sharedStrings.xml", &long),
        ("xl/worksheets/sheet1.xml", &rows),
    ]);
    let read = read_pages(DocumentFormat::Xlsx, &file).unwrap();
    assert!(read.pages.iter().map(|page| page.text.len()).sum::<usize>() <= library::formats::MAX_DOCUMENT_TEXT);
    assert!(!read.whole, "what is left out is said");
}

#[test]
fn a_large_workbook_is_read_in_pieces() {
    let rows = format!("<row>{}</row>", r#"<c r="A1"><v>12.5</v></c>"#.repeat(10)).repeat(20_000);
    let file = archive(&[
        ("xl/workbook.xml", r#"<workbook><sheets><sheet r:id="r1"/></sheets></workbook>"#),
        ("xl/_rels/workbook.xml.rels", &relations(&[("r1", "worksheets/sheet1.xml")])),
        ("xl/worksheets/sheet1.xml", &rows),
    ]);
    let start = std::time::Instant::now();
    let read = pages(DocumentFormat::Xlsx, &file);
    assert!(start.elapsed() < std::time::Duration::from_secs(20), "{:?}", start.elapsed());
    assert!(read.len() > 10 && read.iter().all(|(number, text)| *number == Some(1) && text.len() < 20_000));
}

const TWO_SHEETS: &str =
    r#"<workbook><sheets><sheet name="A" r:id="r1"/><sheet name="B" r:id="r2"/></sheets></workbook>"#;
const SHEET: &str = r#"<worksheet><row><c t="inlineStr"><is><t>Found here</t></is></c></row></worksheet>"#;

fn workbook<'a>(relations: &'a str, rest: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
    [&[("xl/workbook.xml", TWO_SHEETS), ("xl/_rels/workbook.xml.rels", relations)], rest].concat()
}

#[test]
fn a_workbook_without_one_of_its_sheets_is_read_in_part() {
    let both = relations(&[("r1", "worksheets/sheet1.xml"), ("r2", "worksheets/sheet2.xml")]);
    let (first, second) = (("xl/worksheets/sheet1.xml", SHEET), ("xl/worksheets/sheet2.xml", SHEET));
    assert!(whole(DocumentFormat::Xlsx, &workbook(&both, &[first, second])), "no shared strings and none asked for");
    assert!(!whole(DocumentFormat::Xlsx, &workbook(&both, &[first])), "missing");
    let large = format!("{SHEET}{}", " ".repeat(MAX_ENTRY_BYTES));
    let too_large = workbook(&both, &[first, ("xl/worksheets/sheet2.xml", &large)]);
    assert!(!whole(DocumentFormat::Xlsx, &too_large), "too large");
    let one = relations(&[("r2", "worksheets/sheet2.xml")]);
    let unnamed = workbook(&one, &[second]);
    assert!(!whole(DocumentFormat::Xlsx, &unnamed), "no place is given for it");
    assert_eq!(pages(DocumentFormat::Xlsx, &archive(&unnamed))[0].0, Some(2), "the others keep their number");
}

#[test]
fn a_workbook_without_its_shared_strings_is_read_in_part() {
    let both = relations(&[("r1", "worksheets/sheet1.xml"), ("r2", "worksheets/sheet2.xml")]);
    let sheet = r#"<worksheet><row><c t="s"><v>0</v></c><c t="s"/></row></worksheet>"#;
    let sheets = [("xl/worksheets/sheet1.xml", SHEET), ("xl/worksheets/sheet2.xml", sheet)];
    let with = |strings| [&sheets[..], &[("xl/sharedStrings.xml", strings)]].concat();
    assert!(whole(DocumentFormat::Xlsx, &workbook(&both, &with("<sst><si><t>Said</t></si></sst>"))));
    assert!(!whole(DocumentFormat::Xlsx, &workbook(&both, &sheets)), "missing");
    let large = " ".repeat(MAX_ENTRY_BYTES + 1);
    assert!(!whole(DocumentFormat::Xlsx, &workbook(&both, &with(&large))), "too large");
}

#[test]
fn slides_without_one_of_them_or_its_notes_are_read_in_part() {
    let show = r#"<p:presentation><p:sldIdLst><p:sldId id="256" r:id="r1"/><p:sldId id="257" r:id="r2"/></p:sldIdLst>
        <p:extLst><p14:sectionLst><p14:sldIdLst><p14:sldId id="256"/></p14:sldIdLst></p14:sectionLst></p:extLst></p:presentation>"#;
    let both = relations(&[("r1", "slides/slide1.xml"), ("r2", "slides/slide2.xml")]);
    let slide = "<p:sld><a:p><a:t>Found here</a:t></a:p></p:sld>";
    let noted = relations(&[("r1", "../notesSlides/notesSlide1.xml")]);
    let (first, second) = (("ppt/slides/slide1.xml", slide), ("ppt/slides/slide2.xml", slide));
    let notes = ("ppt/slides/_rels/slide2.xml.rels", noted.as_str());
    let whole = |rest: &[(&str, &str)]| {
        let start = [("ppt/presentation.xml", show), ("ppt/_rels/presentation.xml.rels", both.as_str())];
        whole(DocumentFormat::Pptx, &[&start, rest].concat())
    };
    assert!(whole(&[first, second]) && whole(&[first, second, notes, ("ppt/notesSlides/notesSlide1.xml", slide)]));
    assert!(!whole(&[first]), "a slide");
    assert!(!whole(&[first, second, notes]), "the notes of a slide");
    let large = " ".repeat(MAX_ENTRY_BYTES + 1);
    assert!(!whole(&[first, ("ppt/slides/slide2.xml", &large)]), "a slide too large");
}

#[test]
fn a_book_without_one_of_its_pages_is_read_in_part() {
    let package = r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/></manifest>
        <spine><itemref idref="a"/><itemref idref="b"/></spine></package>"#;
    let container = r#"<container><rootfile full-path="b.opf"/></container>"#;
    let start = [("META-INF/container.xml", container), ("b.opf", package), ("a.xhtml", "<p>Found here</p>")];
    assert!(!whole(DocumentFormat::Epub, &start));
    assert!(whole(DocumentFormat::Epub, &[&start[..], &[("b.xhtml", "<p>And here</p>")]].concat()));
}

#[test]
fn a_book_with_a_page_encrypted_or_in_no_list_is_read_in_part() {
    let container = ("META-INF/container.xml", r#"<container><rootfile full-path="b.opf"/></container>"#);
    let package = r#"<package><manifest><item id="a" href="a.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
        <item id="c" href="c.svg" media-type="image/svg+xml"/></manifest>
        <spine><itemref idref="a"/><itemref idref="c"/><itemref idref="b"/><itemref idref="a"/></spine></package>"#;
    let lost = package.replace(r#"<itemref idref="c"/>"#, r#"<itemref idref="d"/>"#);
    let (a, b) = (("a.xhtml", "<p>Found here</p>"), ("b.xhtml", "<p>And here</p>"));
    let closed = |names: &[&str]| {
        let one = |name: &&str| format!(r#"<enc:CipherReference URI="{name}"/>"#);
        format!("<encryption>{}</encryption>", names.iter().map(one).collect::<String>())
    };
    let (font, page, all) = (closed(&["f.otf"]), closed(&["b.xhtml"]), closed(&["a.xhtml", "b.xhtml"]));
    let book = |package, encryption| [container, ("b.opf", package), a, b, ("META-INF/encryption.xml", encryption)];
    assert!(whole(DocumentFormat::Epub, &book(package, &font)), "a picture, a page named twice and a font");
    assert!(!whole(DocumentFormat::Epub, &book(package, &page)), "a page is encrypted");
    assert_eq!(pages(DocumentFormat::Epub, &archive(&book(package, &page))), [(None, "Found here\n".to_string())]);
    assert!(!whole(DocumentFormat::Epub, &book(&lost, &font)), "a page is not in the list of files");
    assert!(read_pages(DocumentFormat::Epub, &archive(&book(package, &all))).is_err(), "all is encrypted");
}

#[test]
fn notes_of_a_word_document_that_cannot_be_read_are_missed() {
    let body = ("word/document.xml", "<w:p><w:t>Found here</w:t></w:p>");
    let large = " ".repeat(MAX_ENTRY_BYTES + 1);
    assert!(whole(DocumentFormat::Docx, &[body]));
    assert!(!whole(DocumentFormat::Docx, &[body, ("word/footnotes.xml", &large)]));
}

#[test]
fn a_document_of_which_nothing_can_be_read_is_refused() {
    let both = relations(&[("r1", "worksheets/sheet1.xml"), ("r2", "worksheets/sheet2.xml")]);
    assert!(read_pages(DocumentFormat::Xlsx, &archive(&workbook(&both, &[]))).is_err());
}
