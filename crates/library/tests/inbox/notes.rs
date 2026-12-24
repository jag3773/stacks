//! Notes completed when their identifier is typed, and by the command: the #3 and #4 cases of
//! `vault.test.ts`.

use library::completion::Completed;

use super::*;

const DRAFT: &str = "References/Draft.md";
const WITH_DOI: &str = "---\ndoi: 10.1000/abc\n---\nmine\n";

fn draft() -> Setup {
    let s = with(&[(DRAFT, WITH_DOI)]);
    s.answer(crossref("10.1000/abc", "Remote Title"));
    s
}

fn complete(s: &Setup, note: &str, mode: Mode) -> Result<Completed, LibraryError> {
    run(s.completer.complete(&path(note), mode))
}

/// Another program saves the note while its lookup is under way.
fn edited_meanwhile(mode: Mode, text: &'static str) -> Result<Completed, LibraryError> {
    let s = draft();
    let (vault, known) = (s.vault.clone(), crossref("10.1000/abc", "Remote Title"));
    s.answer(move |req| {
        vault.disk.put(DRAFT, text);
        known(req)
    });
    let done = complete(&s, DRAFT, mode);
    assert_eq!((s.paths(), s.text(DRAFT)), (vec![DRAFT.to_string()], text.to_string()));
    done
}

#[test]
fn a_note_with_an_identifier_and_no_citekey_is_completed() {
    let s = draft();
    assert!(s.completer.awaits(&path(DRAFT)));
    let done = complete(&s, DRAFT, Mode::Automatic).unwrap();
    let note = path("References/lovelaceRemoteTitle1843.md");
    assert_eq!(done, Completed::Done { note: note.clone(), source: "Crossref".into(), left_kindle_folder: false });
    assert_eq!(s.prop(note.as_str(), "title"), "Remote Title");
    assert_eq!(s.prop(note.as_str(), "status"), "queued");
    assert!(s.text(note.as_str()).ends_with("---\nmine\n"));
    assert!(!s.completer.awaits(&note), "its own rename does not complete it again");
}

#[test]
fn a_note_that_may_not_be_completed_is_left_without_a_request() {
    let off: [fn(&mut Settings); 2] = [|s| s.complete_on_property_edit = false, |s| s.app.automations = false];
    for change in off {
        let s = setup_with(&[(DRAFT, WITH_DOI)], Arc::new(FakePdf(None)), change);
        assert_eq!(complete(&s, DRAFT, Mode::Automatic), Ok(Completed::NotWaiting));
        assert!(s.urls().is_empty());
    }
    let keyed = "---\ndoi: 10.1000/abc\ncitekey: manual\n---\n";
    let s = with(&[("Private/Keep.md", WITH_DOI), (DRAFT, keyed), ("References/broken.md", "---\ndoi: [\n---\n")]);
    for note in ["Private/Keep.md", DRAFT, "References/broken.md", "References/gone.md"] {
        assert_eq!(complete(&s, note, Mode::Automatic), Ok(Completed::NotWaiting), "{note}");
    }
    assert!(s.urls().is_empty() && s.vault.disk.log().is_empty());
}

/// The index can be late: the note itself is what counts.
#[test]
fn a_citekey_the_index_does_not_show_yet_is_seen() {
    let s = draft();
    s.vault.freeze_index();
    s.vault.disk.put(DRAFT, "---\ndoi: 10.1000/abc\ncitekey: manual\n---\n");
    assert!(!s.completer.awaits(&path(DRAFT)));
    s.vault.thaw_index();
    assert!(!s.completer.awaits(&path(DRAFT)));
}

#[test]
fn a_note_that_changes_during_the_lookup_is_not_written() {
    let keyed = "---\ndoi: 10.1000/abc\ncitekey: manual\n---\n";
    assert_eq!(edited_meanwhile(Mode::Automatic, keyed), Ok(Completed::Stale));
    let corrected = "---\ndoi: 10.1000/new\n---\n";
    assert_eq!(edited_meanwhile(Mode::Automatic, corrected), Ok(Completed::Stale));
    assert_eq!(edited_meanwhile(Mode::Asked, corrected), Ok(Completed::Stale));
}

#[test]
fn a_stopped_library_does_not_write_what_a_lookup_found() {
    let s = draft();
    let (library, known) = (s.library.clone(), crossref("10.1000/abc", "Remote Title"));
    s.answer(move |req| {
        library.cancel();
        known(req)
    });
    assert_eq!(complete(&s, DRAFT, Mode::Asked), Err(LibraryError::Cancelled));
    assert_eq!(s.text(DRAFT), WITH_DOI);
}

#[test]
fn a_note_for_a_source_in_the_library_is_left_unless_the_user_asks() {
    let s = draft();
    s.vault.freeze_index();
    s.vault.disk.put("References/known.md", "---\ncitekey: known\ndoi: 10.1000/ABC\n---\n");
    let known = Completed::Duplicate { note: path("References/known.md"), wanted: "10.1000/abc".into() };
    assert_eq!(complete(&s, DRAFT, Mode::Automatic), Ok(known));
    assert_eq!(s.text(DRAFT), WITH_DOI);
    assert!(matches!(complete(&s, DRAFT, Mode::Asked), Ok(Completed::Done { .. })));
}

#[test]
fn an_identifier_no_one_knows_is_told_from_a_network_that_is_down() {
    let s = draft();
    s.answer(|_| Reply::status(404));
    assert_eq!(complete(&s, DRAFT, Mode::Automatic), Ok(Completed::NotFound("10.1000/abc".into())));
    s.offline();
    assert_eq!(complete(&s, DRAFT, Mode::Automatic), Ok(Completed::Unreachable("10.1000/abc".into())));
    assert_eq!(s.text(DRAFT), WITH_DOI);
}

#[test]
fn without_an_identifier_the_command_names_a_note_from_its_properties() {
    let s = with(&[
        ("References/draft.md", "---\ntitle: Talk on Prayer\nauthors: [Bo Chen]\nyear: 2015\n---\n"),
        ("References/bare.md", "---\nyear: 2015\n---\n"),
        ("Notes/n.md", "---\ntitle: T\n---\n"),
    ]);
    let note = path("References/chenTalkPrayer2015.md");
    assert_eq!(complete(&s, "References/draft.md", Mode::Asked), Ok(Completed::Local(note)));
    for refused in ["References/bare.md", "Notes/n.md"] {
        assert!(matches!(complete(&s, refused, Mode::Asked), Err(LibraryError::Invalid(_))), "{refused}");
        assert!(s.has(refused));
    }
    assert!(s.urls().is_empty());
}

#[test]
fn a_batch_gets_a_reason_for_what_was_not_done() {
    let stale = Completed::Stale.into_changed().unwrap_err();
    assert!(!stale.to_string().is_empty());
    assert!(Completed::Unreachable("T".into()).into_changed().is_err());
    assert!(Completed::NotFound("T".into()).into_changed().unwrap_err().to_string().contains('T'));
    assert_eq!(Completed::Local(path("a.md")).into_changed(), Ok(true));
}
