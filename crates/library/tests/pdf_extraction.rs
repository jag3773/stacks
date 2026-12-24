//! From a PDF to the section of a note, through PDFium: the cases of the plugin's `annotations.test.ts`
//! that read PDFs, and the parity of the fixtures with what the plugin wrote for them.

#[path = "../../pdf/tests/common/mod.rs"]
mod common;

use common::*;
use library::{
    annotations::*,
    pdf::{AnnotatedPage, AnnotatedPdf, Opening, RawAnnotation, TextItem},
    pdf_front::{PdfInfo, read_front},
};

/// As the app does: the same shapes, from one crate to the other.
fn item(i: pdf::TextItem) -> TextItem {
    let pdf::TextItem { text, transform, width, height, ends_line, font } = i;
    TextItem { text, transform, width, height, ends_line, font }
}

fn page(p: pdf::AnnotatedPage) -> AnnotatedPage {
    let annotation = |a: pdf::RawAnnotation| RawAnnotation {
        index: a.index,
        subtype: a.subtype.to_string(),
        rect: a.rect,
        quads: a.quads,
        color: a.color,
        contents: a.contents,
        in_reply_to: a.in_reply_to,
    };
    AnnotatedPage {
        number: p.number,
        label: p.label,
        annotations: p.annotations.into_iter().map(annotation).collect(),
        items: p.items.into_iter().map(item).collect(),
        widths: p.widths,
    }
}

fn read(bytes: &[u8]) -> ExtractResult {
    let read = pdf::annotations(bytes).unwrap();
    collect_annotations(&AnnotatedPdf {
        page_count: read.page_count,
        pages: read.pages.into_iter().map(page).collect(),
    })
}

fn extract(pages: &[PageOf]) -> ExtractResult {
    read(&build_pdf(pages, &Options::default()))
}

fn one_page(text: Vec<Text>, annots: Vec<Annot>) -> ExtractResult {
    extract(&[PageOf { text, annots }])
}

/// A mark from `x1` to `x2` on the line at `y`.
fn mark(subtype: &'static str, x1: f64, x2: f64, y: f64, color: &'static [f64]) -> Annot<'static> {
    Annot { quads: line_quad(x1, x2, y), color, ..annot(subtype, [x1, y - 5., x2, y + 12.]) }
}

const YELLOW: &[f64] = &[1., 1., 0.];

fn render(r: &ExtractResult, linktext: &str) -> String {
    let (colors, _) = parse_color_map(DEFAULT_COLOR_MAP);
    render_annotations(&r.annotations, &RenderOptions { linktext, colors: &colors, page_heading_level: 3 })
}

#[test]
fn extraction_matches_the_plugin() {
    if !pdfium() {
        return;
    }
    for name in FIXTURES {
        let file = format!("{name}.pdf");
        let block = render(&read(&fixture(&file)), &file);
        let note = apply_annotation_block("## Annotations\n", &block, "## Annotations");
        let ours = note.strip_prefix("## Annotations\n\n").unwrap();
        let theirs = String::from_utf8(fixture(&format!("{name}.expected.md"))).unwrap();
        // A CMYK colour, cyan here and blue there, and an empty one, black here and none there: PDFium
        // reads them otherwise. The callout differs, no more.
        let known = ["> [!example] Image", "> [!quote] Quote"];
        let differ: Vec<_> = ours.lines().zip(theirs.lines()).filter(|(a, b)| a != b).collect();
        if name == "extra-edge-cases" {
            assert_eq!(ours.lines().count(), theirs.lines().count());
            assert_eq!(differ.len(), 2, "{differ:#?}");
            for ((ours, theirs), known) in differ.iter().zip(known) {
                assert_eq!(theirs.replace(known, "> [!quote] Highlight"), *ours);
            }
        } else {
            assert_eq!(ours, theirs, "{name}: {differ:#?}");
        }
    }
}

#[test]
fn highlighted_text_is_the_words_under_the_highlight_not_the_whole_line() {
    if !pdfium() {
        return;
    }
    // "quick brown" in Helvetica runs from about x = 96 to x = 160.
    let line = text(72., 700., "The quick brown fox jumps over the lazy dog.");
    let r = one_page(vec![line], vec![mark("Highlight", 96., 160., 700., &[1., 0.83, 0.])]);
    let [a] = &r.annotations[..] else { panic!("{r:?}") };
    assert_eq!((a.text.as_str(), a.color, a.kind), ("quick brown", Some("yellow"), AnnotationKind::Highlight));
}

#[test]
fn a_mark_across_lines_joins_them_and_undoes_hyphenation() {
    if !pdfium() {
        return;
    }
    let lines = vec![
        text(72., 700., "Reading becomes useful knowl-"),
        text(72., 685., "edge when it is revisited."),
        text(72., 670., "Not this line."),
    ];
    let quads = [line_quad(72., 300., 700.), line_quad(72., 300., 685.)].concat();
    let r = one_page(lines, vec![Annot { quads, ..mark("Underline", 72., 300., 690., &[1., 0.4, 0.4]) }]);
    let a = &r.annotations[0];
    assert_eq!(a.text, "Reading becomes useful knowledge when it is revisited.");
    assert_eq!((a.kind, a.color), (AnnotationKind::Underline, Some("red")));
}

#[test]
fn comments_replies_sticky_notes_page_labels_order_and_skipped_drawings() {
    if !pdfium() {
        return;
    }
    let first = PageOf { text: vec![text(72., 700., "Front matter")], ..PageOf::default() };
    let lines = vec![text(72., 700., "First line on the page."), text(72., 600., "Lower line on the page.")];
    let note = |rect, contents, reply_to| Annot { contents: Some(contents), reply_to, ..annot("Text", rect) };
    let lower = mark("Highlight", 72., 300., 600., &[0.37, 0.7, 0.21]);
    // Out of reading order on purpose.
    let annots = vec![
        Annot { contents: Some("Follow this up\nsecond line"), ..lower },
        mark("Highlight", 72., 300., 700., &[0.18, 0.66, 0.9]),
        note([10., 10., 30., 30.], "A reply", Some(0)),
        note([500., 750., 520., 770.], "Sticky note", None),
        annot("Ink", [0., 0., 50., 50.]),
        annot("Link", [0., 0., 50., 50.]),
    ];
    let options = Options { roman: Some(1), ..Options::default() };
    let r = read(&build_pdf(&[first, PageOf { text: lines, annots }], &options));
    let got: Vec<_> = r
        .annotations
        .iter()
        .map(|a| (a.kind.as_str(), a.page, a.page_label.as_str(), a.color, a.text.as_str(), a.comments.join("|")))
        .collect();
    let wanted = [
        ("note", 2, "1", None, "", "Sticky note".to_string()),
        ("highlight", 2, "1", Some("blue"), "First line on the page.", String::new()),
        ("highlight", 2, "1", Some("green"), "Lower line on the page.", "Follow this up\nsecond line|A reply".into()),
    ];
    assert_eq!(got, wanted);
    assert_eq!((r.skipped, r.page_count), (1, 2), "the drawing; links are part of the page");
}

#[test]
fn highlights_in_a_monospaced_font_select_exactly_the_covered_words() {
    if !pdfium() {
        return;
    }
    let sentence = "The minimum width is measured in millimeters.";
    let line = || vec![Text { courier: true, ..text(72., 700., sentence) }];
    // Each letter of Courier is 7.2 points wide here.
    let r = one_page(line(), vec![mark("Highlight", 201.6, 302.4, 700., YELLOW)]);
    assert_eq!(r.annotations[0].text, "is measured in");
    assert_eq!(r.pages_without_text, [0; 0]);
    // A narrow highlight over each word gives that word alone.
    let words: Vec<&str> = sentence.split(' ').collect();
    let mut at = 72.;
    let marks = words.iter().map(|word| {
        let from = at;
        at += (word.len() + 1) as f64 * 7.2;
        mark("Highlight", from + 1., at - 7.2 - 1., 700., YELLOW)
    });
    let r = one_page(line(), marks.collect());
    assert_eq!(r.annotations.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), words);
}

#[test]
fn replies_to_replies_are_attached_to_the_highlight_that_started_the_thread() {
    if !pdfium() {
        return;
    }
    let note = |y, contents, to| Annot {
        contents: Some(contents),
        reply_to: Some(to),
        ..annot("Text", [10., y, 30., y + 20.])
    };
    let annots = vec![
        Annot { contents: Some("Root comment"), ..mark("Highlight", 72., 300., 700., YELLOW) },
        note(10., "First reply", 0),
        note(40., "Reply to the reply", 1),
        annot("Ink", [0., 0., 50., 50.]),
        note(70., "Reply to a drawing", 3),
    ];
    let r = one_page(vec![text(72., 700., "A claim worth discussing.")], annots);
    assert_eq!(r.annotations.len(), 1);
    assert_eq!(r.annotations[0].comments, ["Root comment", "First reply", "Reply to the reply"]);
    assert_eq!(r.skipped, 2, "the drawing and the reply to it are counted, not silently dropped");
}

#[test]
fn ids_are_stable_when_a_reader_rewrites_the_file_in_another_order() {
    if !pdfium() {
        return;
    }
    let lines = || vec![text(72., 700., "One"), text(72., 600., "Two")];
    let upper = mark("Highlight", 72., 300., 700., YELLOW);
    let lower = mark("Highlight", 72., 300., 600., YELLOW);
    let ids = |r: ExtractResult| r.annotations.into_iter().map(|a| a.id).collect::<Vec<_>>();
    let first = ids(one_page(lines(), vec![upper.clone(), lower.clone()]));
    let commented = Annot { contents: Some("comment added later"), ..upper };
    assert_eq!(first, ids(one_page(lines(), vec![lower, commented])));
    assert_ne!(first[0], first[1]);
}

#[test]
fn highlights_on_a_page_without_text_are_reported_and_kept_as_page_embeds() {
    if !pdfium() {
        return;
    }
    let quads = tall_quad(72., 300., 650., 40.);
    let r = one_page(Vec::new(), vec![Annot { quads, color: YELLOW, ..annot("Highlight", [72., 600., 300., 700.]) }]);
    assert_eq!((r.pages_without_text.as_slice(), r.annotations[0].text.as_str()), (&[1][..], ""));
    let md = render(&r, "scan.pdf");
    assert!(md.lines().any(|line| line == "> ![[scan.pdf#page=1]]"), "{md}");
}

#[test]
fn the_section_groups_by_page_links_each_item_nests_comments_and_escapes_the_pdf_s_text() {
    if !pdfium() {
        return;
    }
    let annots =
        vec![Annot { contents: Some("Why <b>this</b>?"), ..mark("Highlight", 72., 400., 700., &[1., 0.4, 0.4]) }];
    let page = PageOf { text: vec![text(72., 700., "Text with [[brackets]] and *stars*")], annots };
    let r = read(&build_pdf(&[page], &Options { roman: Some(1), ..Options::default() }));
    let wanted = [
        "### Page i",
        "",
        "> [!important] Important · [[smith2020.pdf#page=1|p. i]]",
        r"> Text with \[\[brackets\]\] and \*stars\*",
        ">",
        "> > [!note] Comment",
        r"> > Why \<b\>this\</b\>?",
        "",
        &format!("^ann-{}", r.annotations[0].id),
    ];
    assert_eq!(render(&r, "smith2020.pdf"), wanted.join("\n"));
}

#[test]
fn a_document_printed_from_a_browser_gives_its_author_date_address_and_day() {
    if !pdfium() {
        return;
    }
    let creator =
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Safari/537.36";
    let url = "https://docs.example.org/document/d/1AbCdEf/mobilebasic";
    let footer = format!("{url} 1/3");
    let body: Vec<String> =
        (0..12).map(|i| format!("Translation agencies who take part in the forum, line {i}.")).collect();
    let sized = |x, y, size, t| Text { size, ..text(x, y, t) };
    let mut lines = vec![
        sized(72., 665., 14., "Translation Quality Standards Comparison Chart"),
        sized(72., 649., 14., "Marta Gonzalez"),
        sized(72., 632., 14., "Feb 9, 2026"),
    ];
    lines.extend(body.iter().enumerate().map(|(i, t)| sized(72., 560. - i as f64 * 14., 11., t)));
    lines.push(sized(20., 770., 8., "11/20/26, 2:04 PM Translation Quality Standards Compared"));
    lines.push(sized(20., 17., 8., &footer));
    let info = &[("Title", "Standards Compared"), ("Creator", creator), ("CreationDate", "D:20261120190433+00'00'")];
    let bytes = build_pdf(&[PageOf { text: lines, annots: Vec::new() }], &Options { info, ..Options::default() });

    let pdf::Opening { info, pages } = pdf::first_pages(&bytes, 3).unwrap();
    let info = PdfInfo::from(Opening {
        title: info.title,
        author: info.author,
        creator: info.creator,
        created: info.created,
        pages: pages.into_iter().map(|items| items.into_iter().map(item).collect()).collect(),
    });
    assert_eq!((info.title.as_deref(), info.author.as_deref()), (Some("Standards Compared"), None));
    assert!(info.text.contains("agencies who take part in the forum, line 11."));
    let front = read_front(&info.lines, info.creator.as_deref(), info.created.as_deref());
    assert_eq!(front.authors, ["Marta Gonzalez"]);
    assert_eq!(front.date.as_deref(), Some("2026-02-09"));
    assert_eq!((front.url.as_deref(), front.accessed.as_deref()), (Some(url), Some("2026-11-20")));
}
