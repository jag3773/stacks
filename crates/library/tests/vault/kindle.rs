use library::traits::LibraryError;

use super::*;

const KINDLE: &str = "---\nkindle-sync:\n  bookId: '42'\n  title: T\nkindle-title: T\nmine: x\n---\nhighlight\n";

/// The highlights the reference lacks, at its end; the real rule is the Kindle module's.
fn add(body: &str, highlights: &str) -> Option<String> {
    (!body.contains(highlights)).then(|| format!("{body}{highlights}"))
}

fn adopt(s: &Setup, kindle: &str) -> Result<String, LibraryError> {
    let (from, to) = (path(kindle), path("References/t.md"));
    run(async { s.library.exclusive().await?.adopt_kindle_note(&from, &to, add) }).map(|p| p.to_string())
}

#[test]
fn a_reference_takes_the_highlights_and_the_place_of_a_kindle_note() {
    let s = with(&[("References/Kindle/b.md", KINDLE), ("References/t.md", "---\ncitekey: t\n---\nmine\n")]);
    assert_eq!(adopt(&s, "References/Kindle/b.md").as_deref(), Ok("References/Kindle/t.md"));
    assert_eq!(
        s.text("References/Kindle/t.md"),
        "---\ncitekey: t\nkindle-sync:\n  bookId: '42'\n  title: T\nkindle-title: T\n---\nmine\nhighlight\n"
    );
    assert_eq!(s.vault.disk.trashed(), ["References/Kindle/b.md"]);
}

#[test]
fn a_reference_stays_when_the_kindle_folder_is_outside_the_library() {
    let s = with(&[("Kindle/b.md", KINDLE), ("References/t.md", "highlight\n")]);
    assert_eq!(adopt(&s, "Kindle/b.md").as_deref(), Ok("References/t.md"));
    assert!(s.text("References/t.md").ends_with("  title: T\nkindle-title: T\n---\nhighlight\n"));
}

#[test]
fn a_kindle_note_that_cannot_be_adopted_is_not_trashed() {
    let s = with(&[("Kindle/b.md", KINDLE), ("References/t.md", "---\na: [\n---\n")]);
    assert!(matches!(adopt(&s, "Kindle/b.md"), Err(LibraryError::Invalid(_))));
    assert!(s.vault.disk.log().is_empty());
}

#[test]
fn the_same_book_is_sought_among_completed_references() {
    let s = with(&[
        ("References/a.md", "---\ntitle: T\n---\n"),
        ("References/b.md", "---\ntitle: T\ncitekey: b\nauthors: [Jo Doe]\n---\n"),
    ]);
    let same = |title: &str, families: &[String]| title == "T" && families == ["Doe"] || families.is_empty();
    assert_eq!(s.library.find_same_book(same, None).unwrap(), Some(path("References/b.md")));
    assert_eq!(s.library.find_same_book(same, Some(&path("References/b.md"))).unwrap(), None);
}

/// Without the property that holds the book's id, the Kindle plugin would never find the book again, and
/// the note that has it would be in the trash.
#[test]
fn a_kindle_note_whose_own_property_cannot_be_carried_over_is_not_trashed() {
    // All its properties are indented: a line that is not would end them.
    let reference = "---\n  citekey: t\n  title: T\n---\nmine\n";
    let s = with(&[("References/Kindle/b.md", KINDLE), ("References/t.md", reference)]);
    let done = adopt(&s, "References/Kindle/b.md");
    assert!(matches!(&done, Err(LibraryError::Invalid(why)) if why.contains("kindle-sync")), "{done:?}");
    assert_eq!((s.text("References/t.md").as_str(), s.vault.disk.trashed()), (reference, vec![]));
}

#[test]
fn every_kindle_property_that_holds_others_is_carried_and_replaces_an_older_one() {
    let kindle = "---\r\nkindle-sync: {bookId: '42', title: T}\r\nkindle-more:\r\n  - a: 1 # why\r\n---\r\nhighlight\n";
    let reference = "---\nkindle-sync:\n  bookId: '7'\ncitekey: t\n---\nmine\n";
    let s = with(&[("References/b.md", kindle), ("References/t.md", reference)]);
    adopt(&s, "References/b.md").unwrap();
    assert_eq!(
        s.text("References/t.md"),
        "---\ncitekey: t\nkindle-sync: {bookId: '42', title: T}\nkindle-more:\n  - a: 1 # why\n---\nmine\nhighlight\n"
    );
}
