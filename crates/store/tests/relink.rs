//! A rename and the links that lead to the file, finished even after a kill.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{Setup, path, setup, small, write};

fn text(s: &Setup, name: &str) -> String {
    fs::read_to_string(s.root.join(name)).unwrap()
}

#[test]
fn links_follow_a_renamed_note_and_nothing_else_changes() {
    let s = small(
        "relink",
        &[
            ("Old.md", "# Old\n[[#Here]] [[Old]]\n"),
            (
                "a.md",
                "---\nsee: \"[[Old]]\"\n---\r\n[[Old]] ![[old#Part|x]] [[Old.md]] `[[Old]]`\r\n| [[Old\\|t]] |\n[[Older]] [[Nick]]",
            ),
            ("dir/b.md", "[[dir/Same]] [[Old]]\n"),
            ("dir/Same.md", "x"),
        ],
    );
    write(&s.root, "Old.md", "---\nalias: Nick\n---\n[[#Here]] [[Old]]\n");
    let mut index = s.index();
    let done = index.rename_and_relink(&path("Old.md"), &path("dir/New name.md")).unwrap();
    assert!(done.failed.is_empty() && done.rewritten.len() == 3, "{done:?}");
    assert_eq!(
        text(&s, "a.md"),
        "---\nsee: \"[[New name]]\"\n---\r\n[[New name]] ![[New name#Part|x]] [[New name.md]] `[[Old]]`\r\n| [[New name\\|t]] |\n[[Older]] [[Nick]]"
    );
    assert_eq!(text(&s, "dir/b.md"), "[[dir/Same]] [[New name]]\n");
    assert_eq!(text(&s, "dir/New name.md"), "---\nalias: Nick\n---\n[[#Here]] [[New name]]\n");
    // The index followed, and nothing is left to finish.
    assert_eq!(index.backlinks(&path("dir/New name.md")).len(), 7);
    assert_eq!(
        fs::read_dir(index.file().parent().unwrap())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .count(),
        0
    );
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
}

#[test]
fn a_link_that_would_reach_another_note_takes_a_path() {
    // `Note` is the neighbour of `a/x`: once it moves, the plain name would reach the other one.
    let s = small(
        "relink-same",
        &[("a/Note.md", "1"), ("b/Note.md", "2"), ("a/x.md", "[[Note]]"), ("y.md", "[[a/Note]] [[b/Note]]")],
    );
    let mut index = s.index();
    index.rename_and_relink(&path("a/Note.md"), &path("c/d/Note.md")).unwrap();
    assert_eq!((text(&s, "a/x.md"), text(&s, "y.md")), ("[[c/d/Note]]".into(), "[[c/d/Note]] [[b/Note]]".into()));
    // A folder moves with the links to everything in it; a plain name that still works stays.
    index.rename_and_relink(&path("b"), &path("e")).unwrap();
    assert_eq!(text(&s, "y.md"), "[[c/d/Note]] [[e/Note]]");
    assert!(index.unresolved().is_empty());
}

#[test]
fn a_refused_rename_changes_nothing() {
    let s = small("relink-taken", &[("a.md", "a"), ("b.md", "[[a]]")]);
    let mut index = s.index();
    assert!(index.rename_and_relink(&path("a.md"), &path("B.md")).is_err());
    assert_eq!(text(&s, "b.md"), "[[a]]");
    assert!(index.finish_renames().unwrap().rewritten.is_empty());
}

#[test]
fn a_picture_is_followed_by_its_name() {
    let s = small(
        "relink-picture",
        &[
            ("img/a.png", "x"),
            ("n.md", "![](img/a.png) ![[a.png|300]]\n"),
            ("only.md", "Text\n\n![A cat](img/a.png)\n"),
        ],
    );
    let mut index = s.index();
    let done = index.rename_and_relink(&path("img/a.png"), &path("img/b.png")).unwrap();
    assert_eq!(done.rewritten.len(), 2);
    assert_eq!(text(&s, "n.md"), "![](img/b.png) ![[b.png|300]]\n");
    assert_eq!(text(&s, "only.md"), "Text\n\n![A cat](img/b.png)\n");
}

/// `![](a.png)` does not say which of two pictures it shows: neither is guessed.
#[test]
fn a_picture_with_a_namesake_only_moves_the_links_that_reach_it() {
    let s = small(
        "relink-namesake",
        &[("x/a.png", "1"), ("y/a.png", "2"), ("n.md", "[[x/a.png]] [[y/a.png]]\n\n![](y/a.png)\n")],
    );
    let mut index = s.index();
    index.rename_and_relink(&path("x/a.png"), &path("x/b.png")).unwrap();
    assert_eq!(text(&s, "n.md"), "[[x/b.png]] [[y/a.png]]\n\n![](y/a.png)\n");
}

/// A Markdown link is a path from its note, an address with `%20`, or a name: each stays what it was.
#[test]
fn markdown_links_follow_a_move_the_way_they_are_written() {
    let s = small(
        "relink-markdown",
        &[
            ("a/Old one.md", "[me](Old%20one.md) [near](near.md) ![](../img/p.png)\n"),
            ("a/near.md", "[t](Old%20one.md#A%20part 'x') [t](<./Old one.md>) `[t](Old%20one.md)` [[Old one|o]]\r\n"),
            (
                "b/far.md",
                "[t](../a/Old%20one.md) [t](a/Old%20one.md) [t](/a/Old%20one) [t](Old%20one) %%[t](Old%20one)%%",
            ),
            ("img/p.png", "x"),
            ("[x].md", "[[a/Old one]] ~~~\n~~~\n[[a/Old one]]\n~~~\n"),
        ],
    );
    let mut index = s.index();
    let done = index.rename_and_relink(&path("a/Old one.md"), &path("c/d/New (1).md")).unwrap();
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(text(&s, "c/d/New (1).md"), "[me](New%20(1).md) [near](../../a/near.md) ![](../../img/p.png)\n");
    assert_eq!(
        text(&s, "a/near.md"),
        "[t](../c/d/New%20(1).md#A%20part 'x') [t](<../c/d/New (1).md>) `[t](Old%20one.md)` [[New (1)|o]]\r\n"
    );
    assert_eq!(
        text(&s, "b/far.md"),
        "[t](../c/d/New%20(1).md) [t](c/d/New%20(1).md) [t](/c/d/New%20(1)) [t](New%20(1)) %%[t](Old%20one)%%"
    );
    assert_eq!(text(&s, "[x].md"), "[[c/d/New (1)]] ~~~\n~~~\n[[a/Old one]]\n~~~\n");
    assert!(index.unresolved().is_empty(), "{:?}", index.unresolved());
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
}

/// `[[Note]]` reached the only one there was: it still does once a nearer one is called so.
#[test]
fn a_new_name_does_not_take_the_links_of_another_note() {
    let s =
        small("relink-taken-over", &[("x/y/Note.md", "1"), ("Old.md", "2"), ("n.md", "[[Note]] [[Old]] [[y/Note]]")]);
    let mut index = s.index();
    index.rename_and_relink(&path("Old.md"), &path("Note.md")).unwrap();
    assert_eq!(text(&s, "n.md"), "[[x/y/Note]] [[Note]] [[y/Note]]");
    // As many folders as before when a part of the path was written.
    index.rename_and_relink(&path("x/y/Note.md"), &path("x/z/Other.md")).unwrap();
    assert_eq!(text(&s, "n.md"), "[[x/z/Other]] [[Note]] [[z/Other]]");
}

/// The same in a note that has no link to what is renamed.
#[test]
fn a_new_name_does_not_take_a_link_from_a_note_that_names_nothing_else() {
    let s =
        small("relink-arriving", &[("x/Note.md", ""), ("Old.md", ""), ("n.md", "[[Note]]"), ("m.md", "[[note|x]]")]);
    let mut index = s.index();
    index.rename_and_relink(&path("Old.md"), &path("Note.md")).unwrap();
    assert_eq!((text(&s, "n.md"), text(&s, "m.md")), ("[[x/Note]]".into(), "[[x/Note|x]]".into()));
}

/// The state a kill leaves: the plan noted, the file renamed, some notes rewritten and others not.
#[test]
fn a_rename_cut_short_is_finished_at_the_next_launch() {
    let s = setup("relink-kill");
    let index = s.index();
    let linking: Vec<String> = {
        let mut from: Vec<String> = index.backlinks(&path("Pier.md")).iter().map(|l| l.from.to_string()).collect();
        from.dedup();
        from
    };
    assert!(linking.len() > 5);
    let targets = serde_json::json!({"Pier": "Quay"});
    let notes: Vec<_> =
        linking.iter().map(|n| serde_json::json!({"note": n, "targets": targets, "text": ""})).collect();
    let plan = serde_json::json!({"from": "Pier.md", "to": "Quay.md", "pictures": false, "notes": notes}).to_string();
    let dead = i32::MAX as u32 - 7;
    let journal = index.file().with_file_name(format!("rename-{dead}.json"));
    drop(index);
    // Killed before the rename: nothing to do.
    fs::write(&journal, &plan).unwrap();
    let mut index = s.index();
    assert!(index.finish_renames().unwrap().rewritten.is_empty() && !journal.exists());
    // Killed after it, with one note rewritten.
    fs::write(&journal, &plan).unwrap();
    fs::rename(s.root.join("Pier.md"), s.root.join("Quay.md")).unwrap();
    let first = text(&s, &linking[0]).replace("[[Pier", "[[Quay");
    write(&s.root, &linking[0], first);
    let done = index.finish_renames().unwrap();
    assert_eq!((done.rewritten.len(), done.failed.len()), (linking.len() - 1, 0), "{done:?}");
    assert!(!journal.exists());
    index.refresh().unwrap();
    assert!(!index.unresolved().iter().any(|l| l.target == "Pier"));
    assert!(index.backlinks(&path("Quay.md")).len() >= linking.len());
    // A damaged plan is dropped.
    fs::write(&journal, "{\"from\": 3").unwrap();
    assert!(index.finish_renames().unwrap().rewritten.is_empty() && !journal.exists());
}
