//! A note put at the end of another, with the links that lead to it, and back.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{Setup, path, small, write};

const HOST: &str = "---\ntags: a\n---\r\n# Host\r\n\r\ntext\r\n";
const SOURCE: &str = "---\nalias: Nick\n---\n# Old\n\nsee [beside](Near.md) and [[Host]] and [[#Part]]\n\n## Part\n";
const LINKS: &str = "[[Old]] ![[old#Part|x]] [[d/Old.md]] [[Nick]] [o](d/Old.md#Part) `[[Old]]` [[Older]]";

fn text(s: &Setup, name: &str) -> String {
    fs::read_to_string(s.root.join(name)).unwrap()
}

fn vault(name: &str) -> Setup {
    small(name, &[("Host.md", HOST), ("d/Old.md", SOURCE), ("d/Near.md", "n"), ("a.md", LINKS), ("b.md", "[[Near]]")])
}

#[test]
fn a_merged_note_goes_to_the_trash_and_its_links_lead_to_the_other() {
    let s = vault("merge");
    let mut index = s.index();
    let merged = index.merge_note(&path("d/Old.md"), &path("Host.md")).unwrap();
    assert!(merged.failed.is_empty(), "{merged:?}");
    // The properties stay in the trash; the links of the text still reach their files.
    assert_eq!(
        text(&s, "Host.md"),
        "---\ntags: a\n---\r\n# Host\r\n\r\ntext\r\n\r\n# Old\r\n\r\nsee [beside](d/Near.md) and [[Host]] and [[#Part]]\r\n\r\n## Part\r\n"
    );
    assert_eq!(
        text(&s, "a.md"),
        "[[Host]] ![[Host#Part|x]] [[Host.md]] [[Host]] [o](Host.md#Part) `[[Old]]` [[Older]]"
    );
    assert_eq!(text(&s, "b.md"), "[[Near]]");
    assert!(!s.root.join("d/Old.md").exists());
    assert_eq!(text(&s, merged.trashed.as_str()), SOURCE);
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump, "the index followed");

    // Undone: every byte is back.
    let done = index.undo_merge(&merged).unwrap();
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(
        (text(&s, "Host.md"), text(&s, "d/Old.md"), text(&s, "a.md")),
        (HOST.into(), SOURCE.into(), LINKS.into())
    );
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
}

#[test]
fn a_note_written_since_keeps_its_text_when_a_merge_is_undone() {
    let s = vault("merge-since");
    let mut index = s.index();
    let merged = index.merge_note(&path("d/Old.md"), &path("Host.md")).unwrap();
    write(&s.root, "a.md", "mine");
    let done = index.undo_merge(&merged).unwrap();
    assert_eq!(done.failed.iter().map(|(note, _)| note.as_str()).collect::<Vec<_>>(), ["a.md"]);
    assert_eq!((text(&s, "a.md"), text(&s, "Host.md")), ("mine".into(), HOST.into()));
}

#[test]
fn a_note_is_not_merged_into_itself_nor_into_another_file() {
    let s = vault("merge-self");
    let mut index = s.index();
    assert!(index.merge_note(&path("Host.md"), &path("Host.md")).is_err());
    assert!(index.merge_note(&path("Host.md"), &path("absent.md")).is_err());
    assert!(index.merge_note(&path("absent.md"), &path("Host.md")).is_err());
    assert_eq!(text(&s, "Host.md"), HOST);
}

/// Another program writes in a note of the merge, at any moment of it: undoing the merge never takes its text away.
#[test]
fn what_another_program_writes_during_a_merge_outlives_its_undo() {
    let s = vault("merge-during");
    let mut index = s.index();
    let mut lost = Vec::new();
    for round in 0..120 {
        for (name, text) in [("Host.md", HOST), ("d/Old.md", SOURCE), ("a.md", LINKS)] {
            write(&s.root, name, text);
        }
        index.refresh().unwrap();
        let name = if round % 2 == 0 { "Host.md" } else { "a.md" };
        let merged = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(std::time::Duration::from_micros(round * 40));
                let staged = s.root.join("other.tmp");
                // As an editor saves: what it had read, and one line more, if nobody wrote in between.
                let was = text(&s, name);
                fs::write(&staged, format!("{was}\ntheirs")).unwrap();
                if text(&s, name) == was {
                    fs::rename(&staged, s.root.join(name)).unwrap();
                }
            });
            index.merge_note(&path("d/Old.md"), &path("Host.md"))
        });
        let merged = merged.unwrap();
        let there = text(&s, name).contains("theirs");
        index.undo_merge(&merged).unwrap();
        if there && !text(&s, name).contains("theirs") {
            lost.push(round);
        }
        assert!(text(&s, "d/Old.md").ends_with("## Part\n"));
    }
    assert!(lost.is_empty(), "lost in the rounds {lost:?}");
}

/// The note that goes is written by another program meanwhile: what it wrote is in the merge, or the note stays.
#[test]
fn what_another_program_writes_in_a_note_being_merged_does_not_go_to_the_trash_unread() {
    let s = vault("merge-source");
    let mut index = s.index();
    let (mut lost, mut stayed) = (Vec::new(), 0);
    for round in 0..120 {
        for (name, text) in [("Host.md", HOST), ("d/Old.md", SOURCE), ("a.md", LINKS)] {
            write(&s.root, name, text);
        }
        index.refresh().unwrap();
        let merged = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(std::time::Duration::from_micros(round * 40));
                fs::write(s.root.join("other.tmp"), format!("{SOURCE}\ntheirs")).unwrap();
                if s.root.join("d/Old.md").exists() {
                    fs::rename(s.root.join("other.tmp"), s.root.join("d/Old.md")).unwrap();
                }
            });
            index.merge_note(&path("d/Old.md"), &path("Host.md"))
        });
        match merged {
            Ok(merged) => {
                if text(&s, merged.trashed.as_str()).contains("theirs") && !text(&s, "Host.md").contains("theirs") {
                    lost.push(round);
                }
            }
            Err(_) => {
                stayed += 1;
                assert!(text(&s, "d/Old.md").contains("theirs"), "round {round}");
                assert_eq!((text(&s, "Host.md"), text(&s, "a.md")), (HOST.into(), LINKS.into()), "round {round}");
            }
        }
    }
    assert!(lost.is_empty(), "only in the trash, in the rounds {lost:?}; the note stayed {stayed} times");
}
