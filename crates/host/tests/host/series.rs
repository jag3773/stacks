//! A completion taken back: the network was asked, the note was named, and nothing does it again by itself.

use library::automatic::Mode;

use super::*;

const DRAFT: &str = "---\ndoi: 10.5555/quiet\n---\nMine.\n";
const FOUND: &str = r#"{"message": {"type": "journal-article", "title": ["Quiet Harbours"], "DOI": "10.5555/quiet",
    "author": [{"given": "Ada", "family": "Quist"}], "issued": {"date-parts": [[2020]]}}}"#;

#[test]
fn a_completion_is_taken_back_and_not_done_again() {
    let disk = disk(&[("References/draft.md", DRAFT), ("Plan.md", "[[draft]]\n")]);
    let server = server::serve(|path| match path.contains("api.crossref.org") {
        true => server::json(FOUND),
        false => server::not_found(),
    });
    let (shelf, note) = (disk.shelf(&server), path("References/draft.md"));
    let series = shelf.series();
    assert!(shelf.completer.awaits(&note));
    assert_eq!(block_on(series.complete(&note)), Ok(true));
    assert!(!disk.names().contains(&"References/draft.md".to_string()), "it was named");
    let done = block_on(shelf.take_back(&series.kept)).unwrap();
    assert_eq!((done.left, disk.text("References/draft.md").as_str()), (vec![], DRAFT));
    assert_eq!(disk.text("Plan.md"), "[[draft]]\n");
    assert!(!shelf.completer.awaits(&note), "that is what was undone");
    assert_eq!(block_on(series.complete(&note)), Ok(true), "asked for, it is done");
    // Written in, it waits again.
    let again = path("References/other.md");
    put(&disk.root, again.as_str(), DRAFT);
    shelf.completer.leave(std::slice::from_ref(&again));
    assert!(!shelf.completer.awaits(&again));
    put(&disk.root, again.as_str(), &DRAFT.replace("Mine", "Yours"));
    assert!(shelf.completer.awaits(&again));
    assert_eq!(block_on(shelf.completer.complete(&again, Mode::Automatic)).map(|_| ()), Ok(()));
}
