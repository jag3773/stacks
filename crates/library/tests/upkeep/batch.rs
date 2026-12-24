use library::{
    batch::{BatchAction, run_batch},
    batch_actions::{BatchActions, BatchScope},
    traits::{HttpError, LibraryError},
};
use logic::lang::in_english;

use super::*;

const A: &str = "References/a.md";

fn library() -> Setup {
    with(&[
        (A, "---\ncitekey: a\ntitle: The Whale\nstatus: queued\ncollections: \"[[Climate]]\"\n---\nSee [[Topic]].\n"),
        ("References/sub/b.md", "---\ncitekey: b\nstatus: reading\n---\n"),
        ("References/Topic.md", "---\nrelated: \"[[a]]\"\n---\n[b](sub/b.md) and [[a#x]], [[Elsewhere]]\n"),
        ("Elsewhere.md", "[[a]] [[Topic]]\n"),
        ("Topics/Climate.md", ""),
    ])
}

fn none() -> FakeHttp {
    FakeHttp::new(|_| Reply::offline())
}

fn names(scope: &BatchScope) -> Vec<&str> {
    scope.files.iter().map(|f| f.stem()).collect()
}

#[test]
fn each_scope_covers_the_references_it_names() {
    let (s, http) = (library(), none());
    let batch = BatchActions::new(&s.library, &http);
    let all = batch.all_references().unwrap();
    assert_eq!(names(&all), ["Topic", "a", "b"]);
    assert_eq!(in_english(|| batch.all_references().unwrap().label), "All references in References");
    assert_eq!(names(&batch.in_folder(&path("References/sub")).unwrap()), ["b"]);
    // From the text and from the properties, each once; notes elsewhere are not references.
    assert_eq!(names(&batch.linked_from(&path("References/Topic.md")).unwrap()), ["a", "b"]);
    assert_eq!(names(&batch.linked_from(&path("Elsewhere.md")).unwrap()), ["a", "Topic"]);
    assert_eq!(names(&batch.linking_to(&path("References/Topic.md")).unwrap()), ["a"]);
    assert_eq!(names(&batch.linking_to(&path("Topics/Climate.md")).unwrap()), ["a"]);
}

#[test]
fn a_plan_says_which_notes_are_left_alone_and_why() {
    let (s, http) = (library(), none());
    let batch = BatchActions::new(&s.library, &http);
    let files = vec![path(A), path("References/sub/b.md"), path("Elsewhere.md")];
    let why = |action| {
        let plan = in_english(|| batch.plan(files.clone(), &action));
        plan.items.into_iter().map(|p| p.skip.unwrap_or_default()).collect::<Vec<_>>()
    };
    let outside = "not in the references folder";
    assert_eq!(why(BatchAction::Status("reading".into())), ["", "already \"reading\"", outside]);
    // The same note by another path is the same collection.
    assert_eq!(
        why(BatchAction::AddCollection("[[Topics/Climate]]".into())),
        ["already in Topics/Climate", "", outside]
    );
    assert_eq!(why(BatchAction::RegenerateCitekey), ["", "", outside]);
    assert_eq!(why(BatchAction::Complete), ["", "no ISBN, DOI, URL or title", outside]);
}

#[test]
fn the_actions_change_one_note_and_say_whether_they_did() {
    let (s, http) = (library(), none());
    let batch = BatchActions::new(&s.library, &http);
    let go = |action: BatchAction| run(batch.apply(&path(A), &action)).unwrap();
    assert!(go(BatchAction::Status("reading".into())));
    assert!(!go(BatchAction::Status("reading".into())));
    assert!(go(BatchAction::AddCollection("[[Energy]]".into())));
    assert!(go(BatchAction::RemoveCollection("[[Topics/Climate]]".into())));
    let text = s.text(A);
    assert!(text.contains("status: reading") && text.ends_with("---\nSee [[Topic]].\n"), "{text}");
    assert_eq!(s.list(A, "collections"), ["[[Energy]]"]);
    assert!(go(BatchAction::RegenerateCitekey));
    assert!(s.vault.disk.text(A).is_none(), "it is renamed after its new citekey");
}

#[test]
fn a_note_without_identifier_is_completed_without_the_network() {
    let (s, http) = (library(), none());
    s.vault.disk.put("References/Untitled.md", "---\ntitle: The Whale\nauthors: [Ada Lovelace]\nyear: 1843\n---\n");
    let batch = BatchActions::new(&s.library, &http);
    assert!(run(batch.apply(&path("References/Untitled.md"), &BatchAction::Complete)).unwrap());
    assert!(http.calls().is_empty());
    let named = s.vault.disk.paths().into_iter().find(|p| p.contains("lovelace")).unwrap();
    assert_eq!(s.prop(&named, "status").as_deref(), Some("queued"));
}

const DOI: &str = "---\ndoi: 10.1000/x\n---\nMine.\n";
const WORK: &str = r#"{"message":{"type":"journal-article","title":["Found"],"author":[{"given":"Ada","family":"Lovelace"}],"issued":{"date-parts":[[1843]]}}}"#;

#[test]
fn a_note_is_completed_from_its_identifier() {
    let s = with(&[("References/n.md", DOI)]);
    let http = FakeHttp::routes(vec![("api.crossref.org/", Reply::json(WORK))]);
    assert!(run(BatchActions::new(&s.library, &http).apply(&path("References/n.md"), &BatchAction::Complete)).unwrap());
    let [note] = &s.vault.disk.paths()[..] else { panic!() };
    assert_eq!(s.prop(note, "title").as_deref(), Some("Found"));
    assert!(s.text(note).ends_with("Mine.\n"));
}

#[test]
fn a_lookup_that_finds_nothing_tells_a_network_that_is_down_from_an_unknown_source() {
    let s = with(&[("References/n.md", DOI)]);
    let ask = |http: FakeHttp| {
        in_english(|| run(BatchActions::new(&s.library, &http).apply(&path("References/n.md"), &BatchAction::Complete)))
            .unwrap_err()
            .to_string()
    };
    assert_eq!(ask(none()), "couldn't reach the network");
    assert_eq!(ask(FakeHttp::routes(Vec::new())), "nothing found for 10.1000/x");
    assert_eq!(s.text("References/n.md"), DOI);
}

#[test]
fn a_note_given_another_identifier_or_removed_during_the_lookup_is_not_written() {
    for (after, wanted) in
        [(Some("---\ndoi: 10.1000/other\n---\n"), "changed during lookup"), (None, "References/n.md does not exist")]
    {
        let s = with(&[("References/n.md", DOI)]);
        let vault = s.vault.clone();
        let http = FakeHttp::new(move |_| {
            match after {
                Some(text) => vault.disk.put("References/n.md", text),
                None => vault.disk.remove("References/n.md"),
            }
            Reply::json(WORK)
        });
        let batch = BatchActions::new(&s.library, &http);
        let why = in_english(|| run(batch.apply(&path("References/n.md"), &BatchAction::Complete))).unwrap_err();
        assert_eq!(why.to_string(), wanted);
        assert_eq!(s.vault.disk.text("References/n.md").as_deref(), after);
    }
}

#[test]
fn others_may_write_in_the_library_while_a_lookup_waits() {
    let s = with(&[("References/n.md", DOI)]);
    let other = s.library.clone();
    let http = FakeHttp::new(move |_| {
        assert!(futures::FutureExt::now_or_never(other.exclusive()).is_some(), "the turn is free");
        Reply::json(WORK)
    });
    assert!(run(BatchActions::new(&s.library, &http).apply(&path("References/n.md"), &BatchAction::Complete)).unwrap());
}

#[test]
fn a_kindle_note_is_completed_by_whoever_knows_how() {
    let kindle = "---\nkindle-sync:\n  bookId: '1'\n  title: The Whale\n  author: H. M.\n---\n";
    let s = with(&[("References/k.md", kindle), ("References/a.md", "")]);
    let http = none();
    let plain = BatchActions::new(&s.library, &http);
    let skip = in_english(|| plain.skip_reason(&path("References/k.md"), &BatchAction::Complete));
    assert_eq!(skip.as_deref(), Some("no ISBN, DOI, URL or title"));
    let asked = std::sync::Mutex::new(Vec::new());
    let complete = |note: &logic::path::VaultPath| -> futures::future::BoxFuture<'_, Result<bool, LibraryError>> {
        asked.lock().unwrap().push(note.clone());
        Box::pin(async { Ok(true) })
    };
    let batch = BatchActions::new(&s.library, &http).with_kindle(&complete);
    assert_eq!(batch.skip_reason(&path("References/k.md"), &BatchAction::Complete), None);
    assert!(run(batch.apply(&path("References/k.md"), &BatchAction::Complete)).unwrap());
    assert_eq!(*asked.lock().unwrap(), [path("References/k.md")]);
}

#[test]
fn a_batch_goes_on_after_a_note_that_fails_and_ends_when_the_library_stops() {
    let (s, http) = (library(), FakeHttp::new(|_| Reply::error(HttpError::Timeout)));
    let batch = BatchActions::new(&s.library, &http);
    let action = BatchAction::Status("shelved".into());
    let files = vec![path(A), path("References/gone.md"), path("References/sub/b.md")];
    let apply = |note| {
        let (batch, action) = (&batch, &action);
        async move { batch.apply(&note, action).await }
    };
    let r = run(run_batch(files.clone(), apply, || false, |_, _, _| {}));
    assert_eq!((r.changed.len(), &r.failed[0].1), (2, &LibraryError::NotFound(path("References/gone.md"))));
    s.library.cancel();
    let action = BatchAction::Status("reading".into());
    let r = run(run_batch(
        files,
        |note| {
            let batch = &batch;
            let action = &action;
            async move { batch.apply(&note, action).await }
        },
        || false,
        |_, _, _| {},
    ));
    assert!(r.cancelled && r.not_run.len() == 3);
}
