use library::settings::Settings;

use super::{journeys::paper, *};

const NOTE: &str = "References/a.md";
const PDF: &str = "References/attachments/a b.pdf";

fn with(command: &str) -> Option<(Disk, Shelf)> {
    let d = made::pdfium().then(|| disk(&[(NOTE, "---\nattachments: [\"[[a b.pdf]]\"]\n---\nMine.\n")]))?;
    put(&d.root, PDF, paper(false));
    d.index.catch_up().unwrap();
    let shelf = d.shelf(&server::empty());
    set(&shelf, |s| s.pre_extraction_command = command.into());
    Some((d, shelf))
}

fn set(shelf: &Shelf, edit: impl FnMut(&mut Settings)) {
    block_on(async { shelf.library.exclusive().await?.change_settings(edit) }).unwrap();
}

#[cfg(unix)]
#[test]
fn the_command_runs_before_an_extraction_that_allows_it() {
    let other = TempDir::new("command");
    fs::write(other.join("marked.pdf"), paper(true)).unwrap();
    let command = format!("test -f {{in}} && cp '{}' {{out}}", other.join("marked.pdf").display());
    let Some((d, shelf)) = with(&command) else { return };
    let done = block_on(shelf.extract_asked(&path(NOTE), false)).unwrap();
    assert_eq!((done.summary.count, done.trouble), (0, None));
    assert!(fs::read(d.root.join(PDF)).unwrap() == paper(false) && !shelf.is_ours(&path(PDF)));
    let done = block_on(shelf.extract_asked(&path(NOTE), true)).unwrap();
    assert_eq!((done.summary.count, done.trouble), (1, None));
    assert!(fs::read(d.root.join(PDF)).unwrap() == paper(true) && shelf.is_ours(&path(PDF)));
    assert!(d.text(NOTE).contains("quick brown") && d.text(NOTE).contains("\nMine.\n"));
    put(&d.root, PDF, paper(false));
    assert!(!shelf.is_ours(&path(PDF)));
}

#[cfg(unix)]
#[test]
fn a_command_that_fails_is_told_and_leaves_the_pdf() {
    for command in ["echo no pen; exit 3", "echo text > {out}", "printf '%%PDF-1.7 not one' > {out}"] {
        let Some((d, shelf)) = with(command) else { return };
        put(&d.root, PDF, paper(true));
        let done = block_on(shelf.extract_asked(&path(NOTE), true)).unwrap();
        assert!(done.summary.count == 1 && done.trouble.is_some(), "{command}: {done:?}");
        assert!(fs::read(d.root.join(PDF)).unwrap() == paper(true), "{command}");
    }
}

#[cfg(unix)]
#[test]
fn a_pdf_the_note_no_longer_has_is_not_replaced() {
    let other = TempDir::new("switched");
    fs::write(other.join("marked.pdf"), paper(true)).unwrap();
    let Some((d, shelf)) = with("true") else { return };
    let second = "References/attachments/second.pdf";
    put(&d.root, second, paper(false));
    d.index.catch_up().unwrap();
    let switched = d.text(NOTE).replace("a b.pdf", "second.pdf");
    fs::write(other.join("note.md"), &switched).unwrap();
    let (marked, note) = (other.join("marked.pdf"), other.join("note.md"));
    let now = d.root.join(NOTE);
    let command = format!("cp '{}' {{out}} && cp '{}' '{}'", marked.display(), note.display(), now.display());
    set(&shelf, |s| s.pre_extraction_command = command.clone());
    let done = block_on(shelf.extract_asked(&path(NOTE), true));
    assert!(fs::read(d.root.join(PDF)).unwrap() == paper(false), "the first PDF is not replaced");
    assert_eq!(d.text(NOTE), switched);
    assert!(done.unwrap_err().to_string().starts_with("The PDF of a is another one since"));
    assert!(!shelf.is_ours(&path(PDF)));
}

#[test]
fn the_tablet_folder_gives_its_pdfs() {
    let (d, tablet) = (disk(&[]), TempDir::new("tablet-files"));
    let shelf = d.shelf(&server::empty());
    assert_eq!(shelf.tablet_files(), None, "no folder is set");
    set(&shelf, |s| s.tablet_folder = tablet.to_str().unwrap().into());
    fs::write(tablet.join("One.PDF"), "12345").unwrap();
    fs::write(tablet.join("notes.txt"), "").unwrap();
    let files = shelf.tablet_files().unwrap();
    assert_eq!(files.iter().map(|(name, stat)| (name.as_str(), stat.size)).collect::<Vec<_>>(), [("One.PDF", 5)]);
    set(&shelf, |s| s.tablet_folder = tablet.join("gone").to_str().unwrap().into());
    assert_eq!(shelf.tablet_files(), None);
}

#[test]
fn one_program_automates() {
    let d = disk(&[]);
    let second = VaultIndex::open_in(&d.root, &d._cache).unwrap();
    let held = d.index.automating();
    assert!(held.is_some() && second.automating().is_none());
    drop(held);
    assert!(second.automating().is_some());
}
