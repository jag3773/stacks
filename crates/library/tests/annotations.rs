//! Annotations as Markdown, ported from the pure half of the plugin's `annotations.test.ts`. The half
//! that reads PDFs is in `pdf_extraction.rs`.

use library::{
    annotations::*,
    pdf::{AnnotatedPage, AnnotatedPdf, PdfReadError, RawAnnotation, TextItem},
};

fn rgb(hex: &str) -> [u8; 3] {
    [1, 3, 5].map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
}

#[test]
fn colours_are_named_by_hue_across_readers_shades() {
    let zotero = [
        ("#ffd400", "yellow"),
        ("#ff6666", "red"),
        ("#5fb236", "green"),
        ("#2ea8e5", "blue"),
        ("#a28ae5", "purple"),
        ("#e56eee", "magenta"),
        ("#f19837", "orange"),
        ("#aaaaaa", "gray"),
    ];
    for (hex, name) in zotero {
        assert_eq!(color_name(rgb(hex)), name, "{hex}");
    }
    assert_eq!(color_name([255, 255, 0]), "yellow");
    assert_eq!(color_name([0, 0, 255]), "blue");
}

#[test]
fn the_colour_map_reads_names_hex_colours_and_labels_and_reports_what_it_cannot_read() {
    let text = "yellow: quote, Quote\r\n#ff6666: danger\ngrey: note, Aside\nchartreuse: tip\nnonsense\n# a comment";
    let (map, errors) = parse_color_map(text);
    let rule = |callout: &str, label: &str| ColorRule { callout: callout.into(), label: label.into() };
    assert_eq!(map["yellow"], rule("quote", "Quote"));
    assert_eq!(map["red"], rule("danger", "Danger"));
    assert_eq!(map["gray"], rule("note", "Aside"));
    assert_eq!(errors, ["chartreuse: tip", "nonsense"]);
    assert_eq!(parse_color_map(DEFAULT_COLOR_MAP).1, [""; 0]);
}

#[test]
fn only_small_letters_continue_a_word_cut_at_the_end_of_a_line() {
    assert_eq!(join_lines(&["Reading makes knowl-", "edge  useful."]), "Reading makes knowledge useful.");
    assert_eq!(join_lines(&["well-", "Known"]), "well- Known");
    assert_eq!(join_lines(&["", "知識は", "力", " and power "]), "知識は力 and power");
}

const NOTE: &str = "---\ntitle: x\n---\n# Title\n\nMy thoughts.\n\n## Annotations\n\nMy note above the block.\n";
const HEADING: &str = "## Annotations";

#[test]
fn the_block_replaces_only_what_is_between_the_markers() {
    let once = apply_annotation_block(NOTE, "> [!quote] one", HEADING);
    assert_eq!(
        once,
        format!(
            "---\ntitle: x\n---\n# Title\n\nMy thoughts.\n\n## Annotations\n\n{START_MARKER}\n> [!quote] one\n\
             {END_MARKER}\n\nMy note above the block.\n"
        )
    );
    let edited = once.replace("My thoughts.", "My thoughts, edited.") + "\nWritten after.\n";
    let twice = apply_annotation_block(&edited, "> [!quote] two", HEADING);
    assert_eq!(current_annotation_block(&twice), Some("> [!quote] two"));
    for kept in ["My thoughts, edited.", "My note above the block.", "Written after."] {
        assert!(twice.contains(kept), "{kept}");
    }
    assert_eq!(apply_annotation_block(&twice, "> [!quote] two", HEADING), twice, "a second time changes nothing");
    let emptied = apply_annotation_block(&twice, "", HEADING);
    assert_eq!(current_annotation_block(&emptied), Some(""));
    assert_eq!(current_annotation_block(NOTE), None);
}

#[test]
fn a_note_without_the_heading_gets_it_at_its_end() {
    let section = format!("## Annotations\n\n{START_MARKER}\nx\n{END_MARKER}\n");
    assert_eq!(apply_annotation_block("Body", "x", HEADING), format!("Body\n\n{section}"));
    assert_eq!(apply_annotation_block("", "x", HEADING), section);
    // A line of the properties that reads like the heading is not it.
    for properties in ["---\na: '## Annotations'\n---\n", "---\na: |\n  text\n## Annotations\n---\n"] {
        let note = format!("{properties}Body\n");
        assert_eq!(apply_annotation_block(&note, "x", HEADING), format!("{note}\n{section}"));
    }
    assert_eq!(apply_annotation_block("Body\n", "x", " "), format!("Body\n\n{START_MARKER}\nx\n{END_MARKER}\n"));
}

#[test]
fn only_the_marked_section_changes() {
    // Line ends of both kinds, spaces at the end, no line end at the end, a separator, an emoji.
    let before = "---\r\ntitle:  x \r\n---\r\n# T\u{e9}tle  \r\n\r\n\t- a \u{1f33f}\n\n## Annotations  \r\n";
    let after = "\r\nafter  \n\n---\n\n## Annotations\nlast line, no end";
    let first = apply_annotation_block(&format!("{before}{after}"), "one", HEADING);
    let start = before.trim_end_matches('\n');
    assert!(first.starts_with(start) && first.ends_with(after), "{first:?}");
    let second = apply_annotation_block(&first, "two\n\n^ann-abc", HEADING);
    let around = |note: &str| {
        let (left, rest) = note.split_once(START_MARKER).unwrap();
        (left.to_string(), rest.split_once(END_MARKER).unwrap().1.to_string())
    };
    assert_eq!(around(&first), around(&second));
    assert_ne!(first, second);
}

#[test]
fn a_start_marker_without_its_end_does_not_swallow_what_follows() {
    // The end marker was deleted by hand, and the user wrote on.
    let note = format!("{START_MARKER}\nold\n\nMy own words.\n");
    let once = apply_annotation_block(&note, "one", HEADING);
    let twice = apply_annotation_block(&once, "two", HEADING);
    assert!(twice.starts_with(&note), "{twice}");
    assert_eq!(current_annotation_block(&twice), Some("two"));
}

#[test]
fn a_heading_inside_a_block_of_code_is_not_the_heading() {
    let note = "# T\n\n```md\n## Annotations\n```\n\n## Annotations\n\nMine.\n";
    let out = apply_annotation_block(note, "x", HEADING);
    assert!(out.starts_with("# T\n\n```md\n## Annotations\n```\n\n## Annotations\n\n<!--"), "{out}");
}

#[test]
fn the_level_of_a_heading_is_its_number_of_signs() {
    assert_eq!([" ## Annotations", "###### x", "Annotations", "##x", ""].map(heading_level), [2, 6, 0, 0, 0]);
}

fn highlight() -> Annotation {
    Annotation {
        id: "abc123".into(),
        kind: AnnotationKind::Highlight,
        page: 2,
        page_label: "2".into(),
        color: Some("yellow"),
        text: "t".into(),
        comments: Vec::new(),
        top: 0.,
        left: 0.,
    }
}

#[test]
fn an_odd_attachment_name_cannot_break_a_page_link() {
    let options = RenderOptions { linktext: "odd]]name|x.pdf", colors: &ColorMap::new(), page_heading_level: 3 };
    let md = render_annotations(&[highlight()], &options);
    assert!(md.contains("[[odd  name x.pdf#page=2|p. 2]]"), "{md}");
    assert_eq!(render_annotations(&[], &options), "");
}

#[test]
fn a_sticky_note_and_several_comments_keep_their_lines() {
    let note = Annotation {
        kind: AnnotationKind::Note,
        text: String::new(),
        comments: vec!["a\n\nb".into(), "c".into()],
        ..highlight()
    };
    let mark = Annotation { comments: vec!["one".into(), "two".into()], ..highlight() };
    let options = RenderOptions { linktext: "x.pdf", colors: &ColorMap::new(), page_heading_level: 9 };
    let md = render_annotations(&[note, mark], &options);
    let wanted = "###### Page 2\n\n> [!note] Note · [[x.pdf#page=2|p. 2]]\n> a\n>\n> b\n> c\n\n^ann-abc123\n\n\
        > [!quote] Highlight · [[x.pdf#page=2|p. 2]]\n> t\n>\n> > [!note] Comment\n> > one\n> >\n> > two\n\n^ann-abc123";
    assert_eq!(md, wanted);
}

fn raw(index: usize, subtype: &str, contents: &str, in_reply_to: Option<usize>) -> RawAnnotation {
    let rect = [10., 10., 30., 30.];
    RawAnnotation { index, subtype: subtype.into(), contents: contents.into(), in_reply_to, rect, ..Default::default() }
}

#[test]
fn replies_that_go_round_in_a_circle_are_counted_not_followed_forever() {
    let annotations = vec![
        raw(0, "Text", "a", Some(1)),
        raw(1, "Text", "b", Some(0)),
        raw(2, "Text", "itself", Some(2)),
        raw(3, "Text", "to nothing", Some(9)),
        raw(4, "Text", "\r\n", Some(9)),
        raw(5, "Text", "a note", None),
        raw(6, "Text", "", None),
    ];
    let page = AnnotatedPage { number: 1, annotations, ..AnnotatedPage::default() };
    let r = collect_annotations(&AnnotatedPdf { page_count: 1, pages: vec![page] });
    assert_eq!((r.annotations.len(), r.skipped), (1, 4), "an empty note and an empty reply are nothing");
    assert_eq!(r.pages_without_text, [0; 0], "a note needs no text");
}

#[test]
fn two_marks_at_one_place_have_two_ids() {
    let annotations = vec![raw(0, "Square", "", None), raw(1, "Square", "", None)];
    let items = vec![TextItem { text: "words".into(), ..TextItem::default() }];
    let page = AnnotatedPage { number: 1, annotations, items, ..AnnotatedPage::default() };
    let r = collect_annotations(&AnnotatedPdf { page_count: 1, pages: vec![page] });
    let ids: Vec<_> = r.annotations.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, [short_hash("1|image|10,10,30,30"), short_hash("1|image|10,10,30,30|1")]);
}

#[test]
fn a_pdf_that_cannot_be_read_says_why_with_its_name() {
    let locked = PdfReadError::Encrypted.message("locked.pdf");
    assert!(locked.starts_with("locked.pdf est protégé par un mot de passe"), "{locked}");
    let english = logic::lang::in_english(|| PdfReadError::Unreadable("cut short".into()).message("bad.pdf"));
    assert_eq!(english, "bad.pdf couldn't be read as a PDF (cut short).");
}
