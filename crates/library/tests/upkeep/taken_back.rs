use library::{
    batch::BatchAction,
    batch_actions::BatchActions,
    library::{Kept, TakenBack},
    merge::merge,
};

use super::{merge::plan, *};

const A: &str = "References/a.md";
const B: &str = "References/b.md";
const C: &str = "Drafts/c.md";

fn library() -> Setup {
    with(&[
        (A, "---\ncitekey: a   # mine\ntitle: 'The Whale'\nauthors: [Ada Lovelace]\nyear: 1843\n---\nSee [[a]].\r\n"),
        (
            B,
            "---\ncitekey: b\ntitle: The Whale\nauthors: [Ada Lovelace]\npublisher: P\nyear: 1843\n---\nOnly here, [[a|x]].\n",
        ),
        (C, "[[b]] and [[a#x]]\n"),
    ])
}

fn back(s: &Setup, kept: &Kept) -> TakenBack {
    run(async { kept.take_back(&s.library.exclusive().await.unwrap()) })
}

fn all(s: &Setup, action: BatchAction) -> Kept {
    let http = FakeHttp::new(|_| Reply::offline());
    let (library, kept) = s.library.keeping();
    let batch = BatchActions::new(&library, &http);
    for note in [A, B] {
        assert_eq!(run(batch.apply(&path(note), &action)), Ok(true));
    }
    kept
}

#[test]
fn a_batch_is_taken_back_byte_for_byte() {
    for action in [
        BatchAction::Status("reading".into()),
        BatchAction::AddCollection("[[Sea]]".into()),
        BatchAction::RegenerateCitekey,
    ] {
        let s = library();
        let before = s.everything();
        let kept = all(&s, action);
        assert!(s.everything() != before && kept.is_whole());
        let done = back(&s, &kept);
        assert_eq!((done.restored, done.left), (vec![path(A), path(B)], vec![]));
        assert_eq!(s.everything(), before);
        assert!(!kept.is_whole(), "once");
    }
}

#[test]
fn a_note_changed_since_keeps_its_text_and_its_name() {
    let s = library();
    let kept = all(&s, BatchAction::RegenerateCitekey);
    let named = s.vault.disk.paths().into_iter().find(|p| p.starts_with("References/lovelace")).unwrap();
    let typed = s.text(&named) + "More.\n";
    s.vault.disk.put(&named, &typed);
    let done = back(&s, &kept);
    assert_eq!(done.left.iter().map(|(note, _)| note.as_str()).collect::<Vec<_>>(), [named.as_str()]);
    assert_eq!(done.restored.len(), 1);
    assert_eq!(s.text(&named), typed);
}

#[test]
fn a_merge_is_taken_back_with_the_links_and_the_note_in_the_trash() {
    let s = library();
    let before = s.everything();
    let (library, kept) = s.library.keeping();
    let plan = plan(&s, A, B);
    let done = run(async { merge(&library.exclusive().await.unwrap(), &[plan]) });
    assert_eq!((done.merged, done.stopped), (1, None));
    assert!(s.vault.disk.text(B).is_none() && s.text(C).starts_with("[[a]]"));
    let done = back(&s, &kept);
    assert_eq!((done.restored, done.left), (vec![path(C), path(A), path(B)], vec![]));
    assert_eq!(s.everything(), before);
}

#[test]
fn a_taken_place_is_left_alone() {
    let s = library();
    let (library, kept) = s.library.keeping();
    let plan = plan(&s, A, B);
    run(async { merge(&library.exclusive().await.unwrap(), &[plan]) });
    s.vault.disk.put(B, "Another.\n");
    let done = back(&s, &kept);
    assert_eq!(done.left.len(), 1);
    assert_eq!(s.text(B), "Another.\n");
}

#[test]
fn a_note_too_large_to_be_kept_is_refused_and_the_pdf_still_comes_back() {
    const PDF: &str = "References/attachments/a.pdf";
    let large = "a".repeat(33 << 20);
    let s = with(&[(A, &large), (PDF, "before")]);
    let (library, kept) = s.library.keeping();
    run(async { library.exclusive().await.unwrap().replace_file(&path(PDF), b"before", b"after", Some(&kept)) })
        .unwrap();
    let why = library.edit_text(&path(A), |text| Ok(format!("{text}b"))).unwrap_err().to_string();
    assert_eq!(why, "a.md: too large to be taken back, so it is left as it is");
    assert!(s.text(A) == large, "the note is not written");
    assert!(kept.is_whole());
    let done = back(&s, &kept);
    assert_eq!((done.restored, done.left), (vec![path(PDF)], vec![]));
    assert_eq!(s.text(PDF), "before");
}

#[test]
fn a_batch_too_large_to_be_taken_back_is_still_done() {
    let large = "a".repeat(33 << 20);
    let s = with(&[(A, &large)]);
    let (library, kept) = s.library.keeping();
    assert_eq!(library.edit_text(&path(A), |text| Ok(format!("{text}b"))), Ok(true));
    assert!(s.text(A).len() == large.len() + 1 && !kept.is_whole());
}
