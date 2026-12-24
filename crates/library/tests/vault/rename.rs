use library::traits::LibraryError;

use super::*;

fn regenerate(s: &Setup, note: &str) -> Result<(String, String), LibraryError> {
    let named = run(async { s.library.exclusive().await?.regenerate_citekey(&path(note)) })?;
    Ok((named.citekey, named.path.to_string()))
}

const SMITH: &str = "---\ntitle: T\nauthors: [Jo Smith]\nyear: 2020\ncitekey: old\n---\nbody\n";

fn smith(other: &str) -> Setup {
    setup(&[("References/old.md", SMITH), (other, "mine")], |s| s.citekey_pattern = "auth.lower + year".into())
}

#[test]
fn rename_refuses_case_only_collision() {
    let s = smith("References/Smith2020.md");
    let (key, at) = regenerate(&s, "References/old.md").unwrap();
    assert_eq!((key.as_str(), at.as_str()), ("smith2020a", "References/smith2020a.md"));
    assert_eq!(s.text("References/Smith2020.md"), "mine");
    assert_eq!(s.text(&at), SMITH.replace("citekey: old", "citekey: smith2020a"));
}

/// The key is free, but not the file name.
#[test]
fn a_file_name_in_use_in_another_case_gets_a_number() {
    let s = setup(&[("References/old.md", SMITH), ("References/t.md", "mine")], |s| {
        s.citekey_pattern = "auth.lower + year".into();
        s.filename_format = "{{title}}".into();
    });
    let (key, at) = regenerate(&s, "References/old.md").unwrap();
    assert_eq!((key.as_str(), at.as_str()), ("smith2020", "References/T 1.md"));
    assert_eq!(s.text("References/t.md"), "mine");
    // Asked again, it keeps the name it has.
    assert_eq!(regenerate(&s, &at).unwrap().1, at);
}

#[test]
fn rename_refuses_nfc_nfd_collision() {
    let note = SMITH.replace("title: T", "title: Cafe\u{301}");
    let s = setup(&[("References/old.md", &note), ("References/CAF\u{c9}.md", "mine")], |s| {
        s.filename_format = "{{title}}".into();
    });
    let (_, at) = regenerate(&s, "References/old.md").unwrap();
    assert_eq!(at, "References/Caf\u{e9} 1.md");
    assert_eq!(s.text("References/CAF\u{c9}.md"), "mine");
    // A citekey with an accent, from a literal of the pattern.
    let s = setup(&[("References/old.md", SMITH), ("References/E\u{301}t.md", "mine")], |s| {
        s.citekey_pattern = "\"\u{e9}t\"".into();
    });
    assert_eq!(regenerate(&s, "References/old.md").unwrap().0, "\u{e9}ta");
}

#[test]
fn links_follow_a_new_citekey() {
    let s = smith("n.md");
    s.vault.disk.put("n.md", "[[old|the paper]] and [[older]]");
    regenerate(&s, "References/old.md").unwrap();
    assert_eq!(s.text("n.md"), "[[smith2020|the paper]] and [[older]]");
}

#[test]
fn a_note_may_change_the_case_of_its_own_name() {
    let s = smith("n.md");
    s.vault.disk.remove("References/old.md");
    s.vault.disk.put("References/SMITH2020.md", SMITH);
    let (key, at) = regenerate(&s, "References/SMITH2020.md").unwrap();
    assert_eq!((key.as_str(), at.as_str()), ("smith2020", "References/smith2020.md"));
    assert!(s.paths().contains(&at));
}

#[test]
fn a_failed_rename_gives_back_the_old_citekey() {
    let s = smith("n.md");
    let busy = LibraryError::Io("busy".into());
    s.vault.disk.fail(Op::Rename, "", busy.clone());
    assert_eq!(regenerate(&s, "References/old.md"), Err(busy));
    assert_eq!(s.text("References/old.md"), SMITH);
    assert_eq!(s.library.citekey_of(&path("References/old.md")), "old");
}

/// The disk refuses the way back too: the message says what the note holds now.
#[test]
fn a_failure_that_cannot_be_undone_says_what_was_done() {
    let s = smith("n.md");
    let disk = s.vault.clone();
    s.vault.disk.fail(Op::Rename, "", LibraryError::Io("busy".into()));
    // The first write passes; from the read that follows it, none does.
    s.vault.after_read(move |vault, p| {
        if vault.text(p.as_str()).is_some_and(|t| t.contains("smith2020")) {
            disk.disk.fail(Op::Write, "", LibraryError::Io("read-only".into()));
        }
    });
    let Err(LibraryError::Io(why)) = regenerate(&s, "References/old.md") else { panic!() };
    assert!(why.contains("References/old.md") && why.contains("busy"), "{why}");
}
