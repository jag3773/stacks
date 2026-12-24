//! Which attachment is a source's main file, ported from the plugin's `attachments.test.ts`.

use library::attachments::{by_preference, extension_of, format_rank, parse_format_list, parse_formats, pick_main};

fn formats(list: &[&str]) -> Vec<String> {
    list.iter().map(|f| f.to_string()).collect()
}

#[test]
fn formats_are_parsed_from_a_comma_list_lower_case_without_dots_or_repeats() {
    assert_eq!(parse_formats("pdf, .EPUB  docx;pdf"), ["pdf", "epub", "docx"]);
    assert!(parse_formats(" ").is_empty());
    assert_eq!(parse_format_list(["PDF", "", "epub"]), ["pdf", "epub"]);
}

#[test]
fn the_main_file_most_preferred_format_first_list_order_among_equals_else_the_first_file() {
    let files = ["x.zip", "b.epub", "a.PDF", "c.pdf"];
    let main = |preferred: &[&str]| pick_main(&files, |f| extension_of(f), &formats(preferred)).copied();
    assert_eq!(main(&["pdf", "epub"]), Some("a.PDF"));
    assert_eq!(main(&["epub", "pdf"]), Some("b.epub"));
    assert_eq!(main(&["docx"]), Some("x.zip"));
    assert_eq!(main(&[]), Some("x.zip"));
    assert_eq!(pick_main(&[], |f: &&str| extension_of(f), &formats(&["pdf"])), None);
    assert_eq!(format_rank("EPUB", &formats(&["pdf", "epub"])), 1);
    assert_eq!(format_rank("zip", &formats(&["pdf", "epub"])), 2);
}

#[test]
fn extensions_come_from_link_paths_ignoring_subpaths_and_folders() {
    assert_eq!(extension_of("a/b.v2/Book.PDF#page=3"), "pdf");
    assert_eq!(extension_of("folder.d/README"), "");
    assert_eq!(extension_of(".hidden"), "");
}

#[test]
fn import_order_puts_preferred_formats_first_and_keeps_the_rest_in_order() {
    let given = formats(&["a.zip", "b.epub", "c.pdf", "d.txt", "e.pdf"]);
    assert_eq!(by_preference(&given, &formats(&["pdf", "epub"])), ["c.pdf", "e.pdf", "b.epub", "a.zip", "d.txt"]);
}
