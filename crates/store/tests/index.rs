//! The index is a copy that can be thrown away: however it was reached, it says the same.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::fs;

use common::{Draw, Setup, fixture, path, same_dump, setup, small, touch, write};
use platform::scratch::TempDir;
use store::{Index, StoreError, Vault, index::State};

#[test]
fn rebuild_equals_refresh() {
    let root = fixture("rebuild"); // with the note of 2 MB
    let s = Setup { vault: Vault::open(&root).unwrap(), cache: TempDir::new("rebuild-cache"), root };
    let mut index = s.index();
    let first = index.dump();
    assert!(first.contains("People/Mira Vane.md") && first.lines().count() > 200, "{first}");
    let stats = index.rebuild().unwrap();
    assert_eq!(stats.reparsed as usize, index.notes().len());
    assert_eq!(index.dump(), first);
}

#[test]
fn refresh_reparses_only_changed() {
    let s = setup("reparse");
    let mut index = s.index();
    assert_eq!(index.refresh().unwrap().reparsed, 0);
    for note in ["Pier.md", "Keeper.md", "Projects/Lens Repair.md"] {
        let text = fs::read_to_string(s.root.join(note)).unwrap();
        write(&s.root, note, text + "\nmore [[Welcome]]\n");
    }
    let stats = index.refresh().unwrap();
    assert_eq!((stats.reparsed, stats.removed), (3, 0));
    assert_eq!(stats.scanned as usize, index.notes().len() + index.files().len());
    // Another date and the same content: read, not parsed again.
    for note in ["Pier.md", "Keeper.md"] {
        touch(&s.root.join(note), 9);
    }
    assert_eq!(index.refresh().unwrap().reparsed, 0);
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
}

#[test]
fn deleted_index_rebuilds() {
    let s = setup("deleted");
    let index = s.index();
    let dump = index.dump();
    let file = index.file().to_path_buf();
    assert!(file.starts_with(s.cache.as_path()) && !file.starts_with(s.root.as_path()));
    drop(index);
    fs::remove_dir_all(&*s.cache).unwrap();
    assert_eq!(s.index().dump(), dump);
}

#[test]
fn corrupt_index_rebuilds() {
    let s = setup("corrupt");
    let index = s.index();
    let (dump, file) = (index.dump(), index.file().to_path_buf());
    drop(index);
    let mut draw = Draw(77);
    let size = fs::metadata(&file).unwrap().len() as usize;
    fs::write(&file, (0..size).map(|_| draw.below(256) as u8).collect::<Vec<_>>()).unwrap();
    assert_eq!(s.index().dump(), dump);
    // Damaged past its header: opening sees nothing, the next refresh does.
    let mut bytes = fs::read(&file).unwrap();
    for byte in &mut bytes[8192..] {
        *byte = draw.below(256) as u8;
    }
    fs::write(&file, bytes).unwrap();
    let mut index = s.index();
    index.notes();
    index.refresh().unwrap();
    assert_eq!(index.dump(), dump);
    // Cut short.
    drop(index);
    fs::File::options().write(true).open(&file).unwrap().set_len(5000).unwrap();
    let mut index = s.index();
    index.refresh().unwrap();
    assert_eq!(index.dump(), dump);
}

#[test]
fn an_index_of_another_version_is_replaced() {
    let s = setup("version");
    let index = s.index();
    let (dump, file) = (index.dump(), index.file().to_path_buf());
    drop(index);
    for sql in ["PRAGMA user_version = 9999", "DROP TABLE links; PRAGMA user_version = 0"] {
        rusqlite::Connection::open(&file).unwrap().execute_batch(sql).unwrap();
        assert_eq!(s.index().dump(), dump, "{sql}");
    }
}

/// Edits drawn at random, taken in by `apply` or by `refresh`: a rebuild says the same.
#[test]
fn random_edits_leave_the_index_as_a_rebuild_would() {
    let s = setup("random");
    let mut index = s.index();
    let mut draw = Draw(20_311_224);
    let folders = ["", "People/", "Projects/", "Projects/Archive/", "New/", "New/Deep/", "Templates/", "Journal/"];
    let names = ["a.md", "b.md", "Pier.md", "c.png", "Caf\u{e9}.md", "Cafe\u{301} 2.md", "Index.md", "d.csv"];
    let texts =
        ["", "# T\n[[Pier]] #x\n", "---\naliases: [Z]\ntags: [t]\n---\n[[Z]]\n", "[[a]] [[New/b]] ![[c.png]]\n"];
    for round in 0..60 {
        let mut changed = Vec::new();
        for _ in 0..=draw.below(4) {
            let file = format!("{}{}", draw.pick(&folders), draw.pick(&names));
            match draw.below(8) {
                0..=3 => write(&s.root, &file, format!("{}{}", draw.pick(&texts), draw.below(50))),
                4 => drop(fs::remove_file(s.root.join(&file))),
                5 => {
                    let other = format!("{}{}", draw.pick(&folders), draw.pick(&names));
                    changed.push(path(&other));
                    if s.root.join(&other).parent().unwrap().is_dir() {
                        fs::rename(s.root.join(&file), s.root.join(&other)).ok();
                    }
                }
                6 => {
                    // A folder goes to the trash whole, or comes back.
                    let folder = draw.pick(&["New", "Projects/Archive"]);
                    changed.push(path(folder));
                    let (here, there) = (s.root.join(folder), s.root.join(".trash").join(folder.replace('/', "-")));
                    if here.is_dir() && !there.exists() {
                        fs::rename(here, there).unwrap();
                    } else if there.is_dir() && !here.exists() {
                        fs::rename(there, here).unwrap();
                    }
                }
                _ => write(&s.root, &file, b"\xff\xfe not text"),
            }
            changed.push(path(&file));
        }
        if draw.below(3) == 0 {
            index.refresh().unwrap();
        } else {
            index.apply(&changed).unwrap();
        }
        let mut fresh = Index::attach(&s.vault, &s.cache.join(format!("fresh-{round}"))).unwrap();
        fresh.refresh().unwrap();
        same_dump(&index.dump(), &fresh.dump(), &format!("round {round}: {changed:?}"));
        assert_eq!(index.unresolved(), fresh.unresolved());
    }
    let dump = index.dump();
    index.rebuild().unwrap();
    assert_eq!(index.dump(), dump);
}

#[test]
fn a_kept_reader_sees_what_another_connection_writes() {
    let s = small("readers", &[("a.md", "[[b]]")]);
    let (mut writer, reader) = (s.index(), s.index());
    assert_eq!(reader.unresolved().len(), 1);
    write(&s.root, "b.md", "# b");
    writer.apply(&[path("b.md")]).unwrap();
    assert_eq!((reader.unresolved().len(), reader.notes().len()), (0, 2));
    // A rebuild by one, and the other still answers.
    writer.rebuild().unwrap();
    assert_eq!((reader.notes().len(), reader.backlinks(&path("b.md")).len()), (2, 1));
}

#[test]
fn the_index_never_goes_among_the_notes() {
    let s = small("inside", &[("a.md", "a")]);
    assert!(matches!(Index::open(&s.vault, &s.root.join("cache")), Err(StoreError::Outside(_))));
    assert!(!s.root.join("cache").exists());
    // Two ways to one vault are one index.
    #[cfg(unix)]
    {
        let link = s.cache.join("link");
        std::os::unix::fs::symlink(&*s.root, &link).unwrap();
        let other = Index::open(&Vault::open(&link).unwrap(), &s.cache).unwrap();
        assert_eq!(other.file(), s.index().file());
    }
}

#[test]
fn progress_is_told_and_a_vault_that_is_gone_is_not_an_empty_one() {
    let s = setup("progress");
    let mut index = Index::attach(&s.vault, &s.cache).unwrap();
    assert!(!index.is_built().unwrap() && index.notes().is_empty());
    let mut told = Vec::new();
    index.refresh_with(&mut |p| told.push(p)).unwrap();
    assert!(index.is_built().unwrap());
    assert_eq!(told.last().unwrap().scanned as usize, index.notes().len() + index.files().len());
    let aside = s.cache.join("aside");
    fs::rename(&*s.root, &aside).unwrap();
    assert!(matches!(index.refresh(), Err(StoreError::NotFound(_))));
    assert!(!index.notes().is_empty());
    fs::rename(&aside, &*s.root).unwrap();
}

#[test]
fn a_note_says_why_it_has_no_text() {
    let mut s = small("states", &[("ok.md", "one two"), ("large.md", &"x ".repeat(600)), ("empty.md", "")]);
    write(&s.root, "latin.md", b"caf\xe9");
    write(&s.root, "zero.md", b"a\0b");
    let mut policy = s.vault.policy().clone();
    policy.max_indexed_bytes = 1000;
    s.vault = Vault::with_policy(&s.root, policy).unwrap();
    let mut index = s.index();
    let state = |index: &Index, name: &str| index.note(&path(name)).unwrap().state;
    assert_eq!(state(&index, "ok.md"), State::Readable);
    assert_eq!(state(&index, "empty.md"), State::Readable);
    assert_eq!(state(&index, "large.md"), State::TooLarge);
    assert_eq!(state(&index, "latin.md"), State::NotUtf8);
    assert_eq!(state(&index, "zero.md"), State::NotUtf8);
    // Repaired, cut or grown: each is read again.
    write(&s.root, "latin.md", "café");
    write(&s.root, "large.md", "short");
    index.refresh().unwrap();
    assert_eq!((state(&index, "latin.md"), state(&index, "large.md")), (State::Readable, State::Readable));
    assert_eq!(index.note(&path("latin.md")).unwrap().words, 1);
}
