//! The vault and its links, on a disk.

use library::{
    library::LinkResolver,
    traits::{LibraryError, VaultAccess},
};
use logic::front::PropertyValue;

use super::*;
use host::IndexLinks;

fn taken(p: &str) -> Result<(), LibraryError> {
    Err(LibraryError::NameTaken(path(p)))
}

#[test]
fn an_edit_from_outside_between_the_read_and_the_write_is_refused() {
    let d = disk(&[("a.md", "mine\n")]);
    let (vault, note) = (d.vault(), path("a.md"));
    let was = vault.read_bytes(&note).unwrap();
    put(&d.root, "a.md", "theirs\n");
    assert_eq!(vault.replace(&note, &was, b"ours\n"), Err(LibraryError::Changed(note.clone())));
    assert_eq!(d.text("a.md"), "theirs\n");
    vault.replace(&note, b"theirs\n", b"ours\n").unwrap();
    assert_eq!(d.text("a.md"), "ours\n");
    fs::remove_file(d.root.join("a.md")).unwrap();
    assert_eq!(vault.replace(&note, b"ours\n", b"x"), Err(LibraryError::NotFound(note)));
    assert!(d.files().is_empty(), "nothing staged is left, and the note does not come back");
}

/// The note one program takes back is the one another has just given its file.
#[test]
fn a_note_written_meanwhile_is_not_sent_to_the_trash() {
    let d = disk(&[("a.md", "theirs\n")]);
    let (vault, note) = (d.vault(), path("a.md"));
    assert_eq!(vault.trash_as_read(&note, b"mine\n"), Err(LibraryError::Changed(note.clone())));
    assert_eq!(d.text("a.md"), "theirs\n");
    vault.trash_as_read(&note, b"theirs\n").unwrap();
    assert!(!vault.exists(&note));
    d.index_is_current();
}

#[test]
fn the_index_follows_every_write() {
    let d = disk(&[("Refs/a.md", "---\nyear: 1\n---\n"), ("Refs/b.md", "[[a]]\n"), ("Refs/plain.md", "[[b]]\n")]);
    let vault = d.vault();
    let year = |p: &str| d.index.read(|index| index.properties(&path(p)));
    let is = |n: f64| vec![("year".to_string(), PropertyValue::Number(n))];
    assert_eq!(year("Refs/a.md"), is(1.));
    vault.write(&path("Refs/a.md"), "---\nyear: 2\n---\n").unwrap();
    assert_eq!(year("Refs/a.md"), is(2.));
    vault.replace(&path("Refs/a.md"), b"---\nyear: 2\n---\n", b"---\nyear: 3\n---\n").unwrap();
    assert_eq!(year("Refs/a.md"), is(3.));
    vault.create(&path("New/deep/c.md"), b"---\nyear: 4\n---\n").unwrap();
    assert_eq!(year("New/deep/c.md"), is(4.));
    // A plain rename leaves the links, and the index knows both names.
    vault.rename(&path("New/deep/c.md"), &path("Refs/d.md")).unwrap();
    assert_eq!((year("New/deep/c.md"), year("Refs/d.md")), (vec![], is(4.)));
    vault.rename_and_relink(&path("Refs/a.md"), &path("Refs/e.md")).unwrap();
    assert_eq!((year("Refs/a.md"), year("Refs/e.md")), (vec![], is(3.)));
    assert_eq!(d.text("Refs/b.md"), "[[e]]\n");
    vault.trash(&path("Refs/e.md")).unwrap();
    assert_eq!(year("Refs/e.md"), vec![]);
    assert!(d.names().contains(&".trash/e.md".to_string()), "{:?}", d.names());
    d.index_is_current();
}

#[test]
fn properties_are_those_of_the_file_even_when_the_index_is_behind() {
    let d = disk(&[
        ("a.md", "---\nyear: 1\n---\n"),
        ("Templates/t.md", "---\nyear: 5\n---\n"),
        ("bom.md", "\u{feff}---\nyear: 6\n---\n"),
    ]);
    let vault = d.vault();
    let year = |p: &str| vault.properties(&path(p)).map(|all| all[0].1.text());
    assert_eq!(year("a.md"), Ok("1".into()));
    put(&d.root, "a.md", "---\nyear: 2020\n---\n");
    put(&d.root, "late.md", "---\nyear: 7\n---\n");
    assert_eq!(year("a.md"), Ok("2020".into()));
    assert_eq!(year("late.md"), Ok("7".into()), "a note the index does not know");
    assert_eq!(year("Templates/t.md"), Ok("5".into()), "the index keeps none for a template");
    assert_eq!(year("bom.md"), Ok("6".into()));
    put(&d.root, "bom.md", "\u{feff}---\nyear: 60\n---\n");
    assert_eq!(year("bom.md"), Ok("60".into()), "the same read from the file");
    assert_eq!(year("no.md"), Err(LibraryError::NotFound(path("no.md"))));
    fs::write(d.root.join("latin.md"), b"---\ntitle: \xe9\n---\n").unwrap();
    assert!(matches!(vault.properties(&path("latin.md")), Err(LibraryError::Invalid(_))));
    assert!(matches!(vault.read(&path("latin.md")), Err(LibraryError::Invalid(_))));
}

#[test]
fn a_taken_name_is_refused_whatever_its_case_and_accents() {
    let d = disk(&[("Refs/Caf\u{e9}.md", "kept\n"), ("b.md", "b\n")]);
    let vault = d.vault();
    let other = "refs/CAFE\u{301}.md";
    assert!(vault.exists(&path(other)), "as on a Mac");
    assert!(matches!(vault.create(&path(other), b"x"), Err(LibraryError::NameTaken(_))));
    assert!(matches!(vault.rename(&path("b.md"), &path(other)), Err(LibraryError::NameTaken(_))));
    assert_eq!(vault.create(&path("b.md"), b"x"), taken("b.md"));
    // The same file is read and written by either name, and keeps its own.
    assert_eq!(vault.read(&path(other)), Ok("kept\n".into()));
    assert_eq!(vault.properties(&path(other)), Ok(vec![]));
    vault.write(&path(other), "new\n").unwrap();
    vault.create(&path("REFS/c.md"), b"c\n").unwrap();
    assert_eq!(d.files().len(), 3);
    assert_eq!(d.text("Refs/Caf\u{e9}.md"), "new\n");
    assert_eq!(fs::read_dir(&*d.root).unwrap().count(), 2, "no second folder");
    d.index_is_current();
    // Its own name may change case.
    vault.rename_and_relink(&path("b.md"), &path("B.md")).unwrap();
    let names: Vec<_> = fs::read_dir(&*d.root).unwrap().flatten().map(|e| e.file_name()).collect();
    assert!(names.contains(&"B.md".into()), "{names:?}");
}

#[test]
fn a_list_is_what_the_disk_holds_without_what_is_hidden() {
    let d =
        disk(&[("Refs/b.md", ""), ("Refs/a/x.pdf", ""), ("Refs/.hidden.md", ""), (".trash/a.md", ""), ("z.md", "")]);
    put(&d.root, "Refs/late.md", "a sync just brought it");
    let vault = d.vault();
    let list = |p: &str| vault.list(&path(p)).unwrap().iter().map(|p| p.to_string()).collect::<Vec<_>>();
    assert_eq!(list("Refs"), ["Refs/a/x.pdf", "Refs/b.md", "Refs/late.md"]);
    assert_eq!(list(""), ["Refs/a/x.pdf", "Refs/b.md", "Refs/late.md", "z.md"]);
    assert_eq!((list("Nowhere"), list("z.md"), list(".trash")), (vec![], vec![], vec![]));
}

#[test]
fn nothing_is_written_under_obsidian_and_the_plugin_is_seen() {
    let d = disk(&[("a.md", "a\n"), (".obsidian/app.json", "{}")]);
    let vault = d.vault();
    let before = d.files();
    let theirs = path(".obsidian/plugins/stacks/data.json");
    assert!(matches!(vault.write(&theirs, "x"), Err(LibraryError::Invalid(_))));
    assert!(matches!(vault.create(&theirs, b"x"), Err(LibraryError::Invalid(_))));
    assert!(matches!(vault.rename(&path("a.md"), &theirs), Err(LibraryError::Invalid(_))));
    assert!(matches!(vault.trash(&path(".Obsidian/app.json")), Err(LibraryError::Invalid(_))));
    assert_eq!(d.files(), before);
    assert_eq!(vault.read(&path(".obsidian/app.json")), Ok("{}".into()), "it can be read");
    assert!(!host::plugin_installed(d.index.vault()));
    put(&d.root, ".obsidian/plugins/stacks/manifest.json", "{}");
    assert!(host::plugin_installed(d.index.vault()));
}

/// The index had not seen this link yet.
#[test]
fn a_link_written_a_moment_ago_follows_a_rename() {
    let d = disk(&[("a.md", ""), ("b.md", "")]);
    put(&d.root, "b.md", "see [[a]] and [it](a.md)\n");
    put(&d.root, "c.md", "---\nabout: \"[[a|A]]\"\n---\n");
    d.vault().rename_and_relink(&path("a.md"), &path("Refs/new.md")).unwrap();
    assert_eq!(d.text("b.md"), "see [[new]] and [it](new.md)\n");
    assert_eq!(d.text("c.md"), "---\nabout: \"[[new|A]]\"\n---\n");
    d.index_is_current();
}

#[test]
fn a_note_whose_link_cannot_be_written_again_is_told() {
    let d = disk(&[("a.md", ""), ("b.md", "[[a]]\n"), ("c.md", "[[a]]\n")]);
    platform::atomic::refuse_writes(&d.index.vault().absolute(&path("b.md")), true);
    let Err(LibraryError::Io(why)) = d.vault().rename_and_relink(&path("a.md"), &path("z.md")) else { panic!() };
    assert!(why.contains("b.md") && !why.contains("c.md"), "{why}");
    assert_eq!((d.text("b.md"), d.text("c.md")), ("[[a]]\n".into(), "[[z]]\n".into()));
    assert!(d.root.join("z.md").exists() && !d.root.join("a.md").exists());
}

#[test]
fn links_are_answered_by_the_index() {
    let d = disk(&[
        ("Refs/smith.md", "---\naliases: [Old Smith]\n---\n"),
        ("Refs/files/Smith.pdf", ""),
        ("Other/smith.pdf", ""),
        ("only.pdf", ""),
    ]);
    let (links, from) = (IndexLinks::new(d.index.clone()), path("Refs/smith.md"));
    let to = |link: &str| links.resolve(link, &from).map(|p| p.to_string());
    assert_eq!(to("smith").as_deref(), Some("Refs/smith.md"));
    assert_eq!(to("Old Smith").as_deref(), Some("Refs/smith.md"));
    assert_eq!(to("files/Smith.pdf").as_deref(), Some("Refs/files/Smith.pdf"));
    assert_eq!(to("nothing"), None);
    let shares = |p: &str| links.shares_name(&path(p));
    assert!(shares("Refs/files/Smith.pdf") && shares("Other/smith.pdf") && shares("New/SMITH.pdf"));
    assert!(!shares("only.pdf") && !shares("Refs/smith.md") && !shares("no.pdf"));
    // The write is known at once.
    d.vault().create(&path("Refs/only.pdf"), b"").unwrap();
    assert!(shares("only.pdf"));
}

/// Taken for an empty folder, the library would make again every reference in it.
#[cfg(unix)]
#[test]
fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
    use std::os::unix::fs::PermissionsExt;
    let d = disk(&[("Refs/a.md", "")]);
    let folder = d.root.join("Refs");
    let allow = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let (refused, listed) = (fs::read_dir(&folder).is_err(), d.vault().list(&path("Refs")));
    allow(0o755);
    if !refused {
        return eprintln!("the administrator reads every folder: skipped");
    }
    assert!(matches!(listed, Err(LibraryError::Io(_))), "{listed:?}");
}

/// The app refreshes and asks while the library writes and renames: all of it ends, and nothing is lost.
#[test]
fn several_threads_share_one_index() {
    let notes: Vec<(String, String)> =
        (0..8).map(|n| (format!("n{n}.md"), format!("[[n{}]]\n", (n + 1) % 8))).collect();
    let d = disk(&notes.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect::<Vec<_>>());
    std::thread::scope(|threads| {
        for n in 0..4 {
            let (vault, index) = (d.vault(), &d.index);
            threads.spawn(move || {
                vault.rename_and_relink(&path(&format!("n{n}.md")), &path(&format!("Refs/m{n}.md"))).unwrap();
                for i in 0..10 {
                    vault.create(&path(&format!("new/{n}-{i}.md")), b"---\nyear: 1\n---\n").unwrap();
                    vault.properties(&path(&format!("new/{n}-{i}.md"))).unwrap();
                }
            });
            threads.spawn(move || {
                for _ in 0..10 {
                    index.write(|index| index.refresh()).unwrap();
                    drop(index.hold());
                    index.read(|index| index.notes().len());
                }
            });
        }
    });
    assert_eq!(d.names().len(), 48);
    for n in 0..8 {
        let (at, to) = (if n < 4 { format!("Refs/m{n}.md") } else { format!("n{n}.md") }, (n + 1) % 8);
        assert_eq!(d.text(&at), if to < 4 { format!("[[m{to}]]\n") } else { format!("[[n{to}]]\n") }, "{at}");
    }
    d.index_is_current();
}
