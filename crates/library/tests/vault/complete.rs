use library::{
    library::Completion,
    traits::{LibraryError, VaultAccess},
};

use super::*;

fn complete(s: &Setup, note: &str, what: &Completion) -> Result<String, LibraryError> {
    run(async { s.library.exclusive().await?.complete(&path(note), what) }).map(|p| p.to_string())
}

fn theirs() -> ReferenceData {
    ReferenceData {
        kind: "book".into(),
        title: "Theirs".into(),
        authors: texts(&["A B"]),
        family_names: texts(&["B"]),
        abstract_text: Some("Theirs".into()),
        source: "test".into(),
        ..ReferenceData::default()
    }
}

#[test]
fn complete_note_keeps_typed_values() {
    let note =
        "---\r\ntitle:   Mine   # typed\r\nabstract: My summary\r\nyear:\r\nmine: [1, 2]\r\n---\r\nBody  \r\n\r\n";
    let s = with(&[("References/n.md", note)]);
    let data = ReferenceData { year: Some(1999), ..theirs() };
    let at = complete(&s, "References/n.md", &Completion { data: Some(&data), ..Completion::default() }).unwrap();
    assert_eq!(at, "References/bTheirs1999.md");
    let after = s.text(&at);
    assert!(
        after.starts_with("---\r\ntitle:   Mine   # typed\r\nabstract: My summary\r\nyear: 1999\r\nmine: [1, 2]\r\n")
    );
    assert!(after.ends_with("---\r\nBody  \r\n\r\n"), "{after:?}");
    assert_eq!(s.list(&at, "authors"), ["[[A B]]"]);
}

#[test]
fn a_note_with_no_identifier_is_named_from_its_properties() {
    let note = "---\ntitle: Talk on Prayer\nauthors: [\"[[Bo Chen]]\"]\nyear: 2015\n---\nmy notes\n";
    let s = with(&[("References/draft.md", note)]);
    let at = complete(&s, "References/draft.md", &Completion { status: Some("queued"), ..Completion::default() });
    assert_eq!(at.as_deref(), Ok("References/chenTalkPrayer2015.md"));
    let after = s.text("References/chenTalkPrayer2015.md");
    assert_eq!(
        after,
        "---\ntitle: Talk on Prayer\nauthors: [\"[[Bo Chen]]\"]\nyear: 2015\ncitekey: chenTalkPrayer2015\nstatus: queued\nadded: 2026-01-31\n---\nmy notes\n"
    );
}

#[test]
fn a_citekey_the_note_has_is_kept_and_names_it() {
    let s = with(&[("References/sub/x.md", "---\ncitekey: \" manual \"\nstatus: reading\n---\n")]);
    let data = theirs();
    let what = Completion { data: Some(&data), status: Some("queued"), ..Completion::default() };
    let at = complete(&s, "References/sub/x.md", &what).unwrap();
    assert_eq!(at, "References/sub/manual.md", "it stays in its subfolder");
    assert_eq!(s.prop(&at, "status").as_deref(), Some("reading"));
    assert_eq!(s.prop(&at, "citekey").as_deref(), Some(" manual "));
}

#[test]
fn a_clip_moves_into_the_references_folder_without_replacing_anything() {
    let s = with(&[("Inbox/clip.md", "clipped"), ("References/bTheirs.md", "mine")]);
    let data = theirs();
    let at = complete(&s, "Inbox/clip.md", &Completion { data: Some(&data), ..Completion::default() }).unwrap();
    assert_eq!(at, "References/bTheirsa.md");
    assert!(s.text(&at).ends_with("---\nclipped"));
    assert_eq!(s.text("References/bTheirs.md"), "mine");
}

#[test]
fn looked_up_values_replace_what_a_clipper_guessed_but_not_what_was_edited_since() {
    let clip = "---\nsource: https://news.example/story\nurl: https://news.example/story\ntitle: Clipper Title\n\
                abstract: Clipper summary\njournal: Clipper Site\nstatus: x\n---\nclipped text\n";
    let s = with(&[("Inbox/s.md", clip)]);
    let clipped = s.library.properties(&path("Inbox/s.md"));
    s.vault.disk.put("Inbox/s.md", clip.replace("Clipper Title", "My Title").replace("Clipper summary", "My summary"));
    let data = ReferenceData {
        journal: Some("Remote Site".into()),
        url: Some("https://news.example/canonical".into()),
        ..theirs()
    };
    let what =
        Completion { data: Some(&data), status: Some("shelved"), clipped: Some(&clipped), ..Completion::default() };
    let at = complete(&s, "Inbox/s.md", &what).unwrap();
    let get = |key| s.prop(&at, key).unwrap();
    assert_eq!((get("title"), get("abstract")), ("My Title".into(), "My summary".into()));
    assert_eq!(get("journal"), "Remote Site", "an untouched clipper value is replaced");
    assert_eq!((get("url"), get("status")), ("https://news.example/story".into(), "x".into()));
    assert_eq!(s.list(&at, "authors"), ["[[A B]]"]);
    assert!(s.text(&at).ends_with("---\nclipped text\n"));
}

/// The user gives the note a citekey between the reading and the writing.
#[test]
fn a_citekey_typed_at_the_last_moment_is_respected() {
    let s = with(&[("References/n.md", "---\ntitle: Mine\n---\n")]);
    s.vault.after_read(|disk, p| {
        if !disk.text(p.as_str()).unwrap().contains("citekey") {
            disk.put(p.as_str(), "---\ntitle: Mine\ncitekey: manual\n---\nmore\n");
        }
    });
    let data = theirs();
    let at = complete(&s, "References/n.md", &Completion { data: Some(&data), ..Completion::default() }).unwrap();
    assert_eq!(at, "References/manual.md");
    assert!(s.text(&at).starts_with("---\ntitle: Mine\ncitekey: manual\n") && s.text(&at).ends_with("more\n"));
}

#[test]
fn a_note_that_cannot_be_renamed_is_put_back_as_it_was() {
    let note = "---\ntitle: Mine\n---\nbody";
    let s = with(&[("References/n.md", note)]);
    let busy = LibraryError::Io("busy".into());
    s.vault.disk.fail_once(Op::Rename, "References/n.md", busy.clone());
    let data = theirs();
    let what = Completion { data: Some(&data), ..Completion::default() };
    assert_eq!(complete(&s, "References/n.md", &what), Err(busy));
    assert_eq!((s.paths(), s.text("References/n.md")), (texts(&["References/n.md"]), note.to_string()));
    assert_eq!(s.library.citekey_of(&path("References/n.md")), "", "the key was given up");
    assert_eq!(complete(&s, "References/n.md", &what).as_deref(), Ok("References/bTheirs.md"));
}

#[test]
fn a_note_whose_properties_cannot_be_edited_is_left_alone() {
    for broken in ["---\ntitle: a: b\n---\nx", "---\ntitle: x\nno end", "---\n- a\n---\n"] {
        let s = with(&[("References/n.md", broken)]);
        let data = theirs();
        let done = complete(&s, "References/n.md", &Completion { data: Some(&data), ..Completion::default() });
        assert!(matches!(done, Err(LibraryError::Invalid(_))), "{broken}");
        assert_eq!(s.text("References/n.md"), broken);
        assert!(s.vault.disk.log().is_empty());
    }
    let s = with(&[]);
    let gone = complete(&s, "References/n.md", &Completion::default());
    assert_eq!(gone, Err(LibraryError::NotFound(path("References/n.md"))));
    s.vault.disk.put("References/n.md", [0xff]);
    assert!(matches!(complete(&s, "References/n.md", &Completion::default()), Err(LibraryError::Invalid(_))));
    assert_eq!(s.vault.read_bytes(&path("References/n.md")), Ok(vec![0xff]));
}
