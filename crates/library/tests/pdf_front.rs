//! What a PDF's first page says of itself, ported from the plugin's `pdffront.test.ts`. Its case that goes
//! through the inbox is in `pdf_extraction.rs`, as far as reading goes.

use library::{
    pdf::{Opening, TextItem},
    pdf_front::*,
};

const CHROME: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) \
    Chrome/157.0.0.0 Safari/537.36";
const DOC_URL: &str = "https://docs.example.org/document/d/1AbCdEf/mobilebasic";

fn line(text: &str, size: f64) -> PdfLine {
    PdfLine { text: text.into(), size, y: 0. }
}

/// A title block, then ten lines of body text at 11 points.
fn page(top: &[(&str, f64)]) -> Vec<PdfLine> {
    let body =
        (0..10).map(|i| line(&format!("Body text line {i} that runs on for a while like a paragraph does."), 11.));
    top.iter().map(|(text, size)| line(text, *size)).chain(body).collect()
}

fn authors(top: &[(&str, f64)]) -> Vec<String> {
    read_front(&page(top), None, None).authors
}

/// An online document printed to PDF from Chrome, as its first page reads.
fn printed() -> Vec<PdfLine> {
    let mut lines = page(&[
        ("Translation Quality Standards Comparison Chart", 14.),
        ("Marta Gonzalez", 14.),
        ("Feb 9, 2026", 14.),
        ("1. SCOPE", 12.),
    ]);
    lines.push(line("11/20/26, 2:04 PM Translation Quality Standards Compared", 8.));
    lines.push(line(&format!("{DOC_URL} 1/3"), 8.));
    lines
}

#[test]
fn the_byline_under_the_title_gives_the_author_and_the_date() {
    let front = read_front(&printed(), None, None);
    assert_eq!(front.authors, ["Marta Gonzalez"]);
    assert_eq!(front.date.as_deref(), Some("2026-02-09"));
}

#[test]
fn a_page_printed_from_a_browser_gives_its_address_and_the_day_it_was_printed() {
    let front = read_front(&printed(), Some(CHROME), Some("D:20261120190433+00'00'"));
    assert_eq!(front.url.as_deref(), Some(DOC_URL));
    assert_eq!(front.accessed.as_deref(), Some("2026-11-20"));
}

#[test]
fn an_address_is_only_taken_from_a_pdf_a_browser_printed() {
    let front = read_front(&printed(), Some("Microsoft Word"), Some("D:20261120190433"));
    assert_eq!((front.url, front.accessed), (None, None));
}

#[test]
fn by_names_the_authors_several_of_them_with_or_without_a_date() {
    let lines = page(&[("A Study of Things", 18.), ("By Ana Lima, Bo Chen and Marta van der Berg", 13.)]);
    let front = read_front(&lines, None, None);
    assert_eq!(front.authors, ["Ana Lima", "Bo Chen", "Marta van der Berg"]);
    assert_eq!(front.date, None);
}

#[test]
fn a_heading_or_subtitle_beside_the_title_is_not_taken_for_an_author() {
    let none = [""; 0];
    // No date and no "By": a short line with capitals could be anything.
    assert_eq!(authors(&[("Annual Report", 18.), ("Field Practices Compared", 14.)]), none);
    // The title itself is never the author, even next to a date.
    assert_eq!(authors(&[("Marta Gonzalez", 18.), ("March 2024", 14.)]), none);
    // The label of a document, or an organization, beside the date is not a person.
    for (title, label, date) in [
        ("Mission Command", "White Paper", "3 April 2012"),
        ("Northern Timeline", "Harbour Film", "January 2018"),
        ("Lead Indicators", "Northern Text Translators", "October 15, 2021"),
        ("Staff Interview", "Candidate Interview Questionnaire", "August 2023"),
    ] {
        assert_eq!(authors(&[(title, 18.), (label, 14.), (date, 14.)]), none, "{label}");
    }
    // A line in the body, past the title block, is not read.
    let mut lines = page(&[("Title Here", 18.)]);
    lines.insert(4, line("Feb 9, 2026", 11.));
    lines.insert(4, line("Ana Lima", 11.));
    assert_eq!(read_front(&lines, None, None).authors, none);
}

#[test]
fn a_title_block_in_the_size_of_the_body_gives_nothing() {
    let front = read_front(&page(&[("Plain Title", 11.), ("Ana Lima", 11.), ("Feb 9, 2026", 11.)]), None, None);
    assert_eq!(front, PdfFront::default());
    assert_eq!(read_front(&[], Some(CHROME), Some("soon")), PdfFront::default());
}

#[test]
fn items_become_lines_with_the_size_of_their_largest_font() {
    let item = |text: &str, size: f64, y: f64, ends_line: bool| TextItem {
        text: text.into(),
        transform: [size, 0., 0., size, 72., y],
        ends_line,
        ..TextItem::default()
    };
    let turned = TextItem { text: "side".into(), transform: [0., 9., -9., 0., 20., 300.], ..TextItem::default() };
    let items = vec![
        item(" ", 40., 9., false),
        item("The  Ways ", 14., 700., false),
        item("of Water", 18., 701., true),
        item("", 0., 0., true),
        turned,
    ];
    let lines = page_lines(&items);
    let wanted = [("The Ways of Water", 18., 700.), ("side", 9., 300.)];
    assert_eq!(lines, wanted.map(|(text, size, y)| PdfLine { text: text.into(), size, y }));

    let opening = Opening { title: Some("  ".into()), pages: vec![items.clone(), items], ..Opening::default() };
    let info = PdfInfo::from(opening);
    assert_eq!((info.title, info.lines), (None, lines));
    assert_eq!(info.text, "  The  Ways  of Water  side\n  The  Ways  of Water  side");
}
