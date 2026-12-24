//! Notes of the Kindle Highlights plugin, ported from the pure half of the plugin's `kindle.test.ts`. The
//! other half completes notes in a vault: it comes with completion.

use library::kindle::*;
use logic::front::{PropertyValue, properties};

const HIGHLIGHTS: &str = "Speed depends on stability. — location: \
    [147](kindle://book?action=open&asin=B07B9F83WM&location=147) ^ref-11111\n\n---\n\n\
    Measure outcomes, not output. — location: \
    [302](kindle://book?action=open&asin=B07B9F83WM&location=302) ^ref-22222\n\n---";

fn book(title: &str, author: &str) -> KindleBook {
    KindleBook { book_id: "B1".into(), title: title.into(), author: author.into() }
}

fn same(title: &str, author: &str, other: &str, family: &str) -> bool {
    same_book(&book(title, author), other, &[family.to_string()])
}

fn text(key: &str, value: &str) -> (String, PropertyValue) {
    (key.to_string(), PropertyValue::Text(value.to_string()))
}

#[test]
fn a_kindle_note_is_known_by_its_flat_properties() {
    let flat = [text("kindle-bookId", " B1 "), text("kindle-title", "T"), text("kindle-author", "A B")];
    assert_eq!(kindle_book(&flat), Some(book("T", "A B")));
    assert_eq!(kindle_book(&[text("title", "Not Kindle")]), None);
    assert_eq!(kindle_book(&[("kindle-bookId".into(), PropertyValue::Null)]), None);
}

#[test]
fn a_kindle_note_is_known_by_the_nested_properties_of_older_versions() {
    let nested = "---\nkindle-sync:\n  bookId: 'B2'\n  title: 'Lean: speed, scale and more'\n  author: 'C D, E F'\n  \
        asin: B2\n  highlightsCount: 2\n---\n";
    let properties = properties(nested);
    let wanted =
        KindleBook { book_id: "B2".into(), title: "Lean: speed, scale and more".into(), author: "C D, E F".into() };
    assert_eq!(kindle_book(&properties), Some(wanted), "{properties:?}");
    assert_eq!(kindle_properties(&properties), properties);
}

#[test]
fn only_the_kindle_plugin_s_own_properties_are_taken_over() {
    let all = [text("title", "x"), text("kindle-bookId", "B1"), text("kindle", "y"), text("kindle-asin", "B1")];
    assert_eq!(kindle_properties(&all), [text("kindle-bookId", "B1"), text("kindle-asin", "B1")]);
}

#[test]
fn amazon_s_author_line_becomes_names_without_degrees() {
    let three = ["Nicole Forsgren", "Jez Humble", "Gene Kim"];
    assert_eq!(kindle_authors("Nicole Forsgren PhD, Jez Humble, and Gene Kim"), three);
    assert_eq!(kindle_authors("Dr. Henry Cloud & John Townsend"), ["Henry Cloud", "John Townsend"]);
    assert_eq!(kindle_authors("Chip Heath and Dan Heath"), ["Chip Heath", "Dan Heath"]);
    assert!(same(
        "Accelerate: The Science…",
        "Nicole Forsgren PhD, Jez Humble",
        "Accelerate: the science behind DevOps",
        "Forsgren"
    ));
}

#[test]
fn a_family_name_first_is_put_in_display_order() {
    assert_eq!(kindle_authors("Lewis, C. S."), ["C. S. Lewis"]);
    assert_eq!(kindle_authors("Forsgren, Nicole;Humble, Jez"), ["Nicole Forsgren", "Jez Humble"]);
    assert_eq!(kindle_authors("Jez Humble, Gene Kim"), ["Jez Humble", "Gene Kim"]);
    assert_eq!(kindle_authors(" ; "), [""; 0]);
}

#[test]
fn the_same_book_has_the_same_title_before_any_subtitle_and_the_first_author() {
    let (title, author) = ("The Forgotten Ways: Reactivating Apostolic Movements", "Alan Hirsch");
    assert!(same(title, author, "The forgotten ways: reactivating the missional church", "Hirsch"));
    assert!(!same(title, author, "The Forgotten Ways Handbook", "Hirsch"), "another title");
    assert!(!same(title, author, "The Forgotten Ways", "Smith"), "another author");
    assert!(!same("Scrum", "Jeff Sutherland", "Scrum: a breathtakingly brief and agile introduction", "Sims"));
    assert!(!same("", author, "", "Hirsch") && !same("T", "", "T", ""), "nothing to compare");
}

#[test]
fn two_volumes_of_a_work_are_two_books_and_a_volume_can_be_written_in_several_ways() {
    let (v2, author) = ("Systematic Theology: Volume 2", "Wolfhart Pannenberg");
    assert!(!same(v2, author, "Systematic Theology: Volume 1", "Pannenberg"));
    assert!(same(v2, author, "Systematic theology: Vol. II", "Pannenberg"));
    assert!(same(v2, author, "Systematic Theology", "Pannenberg"), "only one names a volume");
    let tolkien = "J. R. R. Tolkien";
    assert!(same("The Lord of the Rings (Book Two)", tolkien, "The Lord of the Rings: Book 2", "Tolkien"));
    let revelation = "The Book of Revelation";
    assert!(same(revelation, "Richard Bauckham", revelation, "Bauckham"), "'of' is no number");
    let numbers = ["Vol. XIV", "Part Zero", "Book 007", "Tome cxc", "Book iiv", "Notes"].map(volume_of);
    assert_eq!(numbers, [Some(14), Some(0), Some(7), Some(190), None, None]);
}

#[test]
fn amazon_s_series_and_edition_in_brackets_are_left_out_of_the_comparison() {
    let title = "Mistborn (The Mistborn Saga Book 1)";
    assert!(same(title, "Brandon Sanderson", "Mistborn: The Final Empire", "Sanderson"));
    assert!(same("Mere Christianity (C.S. Lewis Signature Classics)", "C. S. Lewis", "Mere Christianity", "Lewis"));
}

#[test]
fn a_reference_made_from_the_kindle_note_says_where_it_comes_from() {
    let data = from_kindle(&book("T", "Lewis, C. S."));
    assert_eq!((data.kind.as_str(), data.title.as_str()), ("book", "T"));
    assert_eq!((data.authors, data.family_names), (vec!["C. S. Lewis".to_string()], vec!["Lewis".to_string()]));
    assert_eq!(data.source, "l'extension Kindle");
}

#[test]
fn highlights_are_added_once() {
    let reference = "# Accelerate\n\nMy notes.\n";
    let kindle = format!("# Accelerate\n\n## Kindle highlights\n\n{HIGHLIGHTS}\n");
    let once = add_kindle_highlights(reference, &kindle).unwrap();
    // The title is left out, and so is the separator at the end.
    let added = HIGHLIGHTS.strip_suffix("\n\n---").unwrap();
    assert_eq!(once, format!("{reference}\n## Kindle highlights\n\n{added}\n"));
    assert_eq!(add_kindle_highlights(&once, &kindle), None);
    let edited = once.replace("Speed depends on stability.", "Speed depends on stability (my edit).");
    assert_eq!(add_kindle_highlights(&edited, HIGHLIGHTS), None, "an edited highlight keeps its block ID");
    // An old line separator ends a line too.
    assert_eq!(add_kindle_highlights(&once, "Edited. ^ref-11111 \u{2028}more"), None);
    let more = add_kindle_highlights(&once, &format!("{HIGHLIGHTS}\n\nNew one. ^ref-33333")).unwrap();
    assert!(more.ends_with(" ^ref-22222\n\nNew one. ^ref-33333\n"), "{more}");
}

#[test]
fn a_block_of_code_is_one_paragraph_whatever_it_holds() {
    let code = "```\n# not a heading\n\n---\n\n~~~\nx\n````";
    let out = add_kindle_highlights("", &format!("## H\n\n{code}\n\n\n  indented\nlines  \n\n~~~\nleft open\n\n# x"))
        .unwrap();
    assert_eq!(out, format!("## H\n\n{code}\n\n  indented\nlines\n\n~~~\nleft open\n\n# x\n"));
    assert_eq!(add_kindle_highlights(&out, code), None);
}
