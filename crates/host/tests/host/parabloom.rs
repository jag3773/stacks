use super::{
    made::{Annot, Options, PageOf, annot, build_pdf, line_quad, text},
    *,
};

const NOTE: &str = "References/a.md";
const PDF: &str = "References/attachments/it's a b.pdf";
const LINES: [&str; 3] = [
    "The keeper of the lighthouse counts the ships that pass by,",
    "writes the weather in his book every evening,",
    "and goes to bed when the lamp is lit.",
];

fn marked() -> Vec<u8> {
    let page = PageOf {
        text: LINES.iter().enumerate().map(|(i, line)| text(72., 600. - 14. * i as f64, line)).collect(),
        annots: vec![Annot {
            quads: line_quad(72., 130., 600.),
            color: &[1., 1., 0.],
            ..annot("Highlight", [72., 597., 130., 610.])
        }],
    };
    build_pdf(&[page], &Options::default())
}

fn source() -> Option<(Disk, Shelf)> {
    let note = "---\nattachments: [\"[[it's a b.pdf]]\"]\n---\nMine.\n";
    let d = made::pdfium().then(|| disk(&[(NOTE, note)]))?;
    put(&d.root, PDF, marked());
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    assert!(platform::companion::parabloom().is_some(), "Run `cargo xtask parabloom` first");
    Some((d, shelf))
}

#[test]
fn a_highlight_becomes_its_paragraph_and_comes_back() {
    let Some((d, shelf)) = source() else { return };
    shelf.extract(&path(NOTE)).unwrap();
    let before = d.text(NOTE);
    assert!(!before.contains("evening"), "{before}");
    let series = shelf.series();
    let done = block_on(shelf.expand_highlights(&path(NOTE), &series)).unwrap();
    assert_eq!((done.summary.count, done.summary.changed, done.trouble), (1, true, None));
    assert!(d.text(NOTE).contains("Mine.\n") && d.text(NOTE).contains(&LINES.join(" ")), "{}", d.text(NOTE));
    assert!(fs::read(d.root.join(PDF)).unwrap() != marked() && shelf.is_ours(&path(PDF)));
    let after = d.text(NOTE);
    let again = block_on(shelf.expand_highlights(&path(NOTE), &shelf.series())).unwrap();
    assert_eq!((again.summary.count, again.summary.changed, again.trouble), (1, false, None));
    assert_eq!(d.text(NOTE), after);
    let left = block_on(shelf.take_back(&series.kept)).unwrap().left;
    assert_eq!(left.iter().map(|(file, _)| file.as_str()).collect::<Vec<_>>(), [PDF]);
}

#[test]
fn undo_gives_the_pdf_and_the_note_back() {
    let Some((d, shelf)) = source() else { return };
    shelf.extract(&path(NOTE)).unwrap();
    let before = d.text(NOTE);
    let series = shelf.series();
    block_on(shelf.expand_highlights(&path(NOTE), &series)).unwrap();
    assert!(series.kept.is_whole() && d.text(NOTE) != before);
    let back = block_on(shelf.take_back(&series.kept)).unwrap();
    assert!(back.left.is_empty(), "{back:?}");
    assert!(d.text(NOTE) == before && fs::read(d.root.join(PDF)).unwrap() == marked());
    assert!(shelf.is_ours(&path(PDF)), "what the app does by itself does not take it for a save of another program");
}

#[test]
fn a_note_too_large_for_undo_is_left_and_the_pdf_comes_back() {
    let Some((d, shelf)) = source() else { return };
    let large = d.text(NOTE) + &"A line of a very long note.\n".repeat((33 << 20) / 28);
    put(&d.root, NOTE, &large);
    d.index.catch_up().unwrap();
    let series = shelf.series();
    let done = block_on(shelf.expand_highlights(&path(NOTE), &series));
    assert!(fs::read(d.root.join(PDF)).unwrap() != marked(), "the PDF was expanded");
    assert!(series.kept.is_whole(), "it can be taken back");
    assert!(done.unwrap_err().to_string().contains("too large to be taken back"));
    assert!(d.text(NOTE) == large);
    let back = block_on(shelf.take_back(&series.kept)).unwrap();
    assert!(back.left.is_empty() && fs::read(d.root.join(PDF)).unwrap() == marked(), "{back:?}");
}

#[test]
fn a_note_that_cannot_be_written_leaves_the_pdf_alone() {
    let Some((d, shelf)) = source() else { return };
    put(&d.root, NOTE, "---\na: &x 1\nb: *x\nattachments: [\"[[it's a b.pdf]]\"]\n---\nMine.\n");
    d.index.catch_up().unwrap();
    let series = shelf.series();
    assert!(block_on(shelf.expand_highlights(&path(NOTE), &series)).is_err());
    assert!(!series.kept.is_whole() && fs::read(d.root.join(PDF)).unwrap() == marked());
}

#[test]
fn the_command_of_the_settings_finds_it_too() {
    let Some((d, shelf)) = source() else { return };
    let command = "parabloom --indent-x 45 {in} {out}";
    let set = async { shelf.library.exclusive().await?.change_settings(|s| s.pre_extraction_command = command.into()) };
    block_on(set).unwrap();
    let done = block_on(shelf.extract_asked(&path(NOTE), true)).unwrap();
    assert_eq!((done.summary.count, done.trouble), (1, None));
    assert!(d.text(NOTE).contains(&LINES.join(" ")), "{}", d.text(NOTE));
}
