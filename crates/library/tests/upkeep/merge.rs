use library::{
    duplicates::ChangeKind,
    maintenance::duplicate_groups,
    merge::{MergeOutcome, MergePlan, merge, plan_merge},
    traits::LibraryError,
};
use logic::lang::in_english;

use super::*;

pub fn plan(s: &Setup, keep: &str, drop: &str) -> MergePlan {
    plan_merge(&s.library, &path(keep), &path(drop)).unwrap()
}

pub fn go(s: &Setup, plans: &[MergePlan]) -> MergeOutcome {
    run(async { merge(&s.library.exclusive().await.unwrap(), plans) })
}

const KEEP: &str = "References/smith2020.md";
const DROP: &str = "References/smith2020a.md";
const DRAFT: &str = "Drafts/essay.md";

fn pair() -> Setup {
    with(&[
        (KEEP, "---\ncitekey: smith2020\ndoi: 10.1000/x\ntitle: T\ncollections: [\"[[A]]\"]\n---\n# T\n\nShared.\n"),
        (
            DROP,
            "---\ncitekey: smith2020a\ndoi: 10.1000/X\ntitle: T\npublisher: P\ncollections: [\"[[B]]\"]\n---\n# T\n\nShared.\n\nOnly in the duplicate, see [[smith2020a#^x]].\n",
        ),
        (
            DRAFT,
            "---\nrelated: \"[[smith2020a]]\"\n---\nAs [[smith2020a|Smith]] says, and ![[smith2020a]]. `[[smith2020a]]` in code stays.\n",
        ),
        ("Drafts/other.md", "No links here."),
    ])
}

#[test]
fn a_merge_fills_joins_copies_the_text_points_the_links_and_sends_the_other_to_the_trash() {
    let s = pair();
    let groups = duplicate_groups(&s.library).unwrap();
    assert_eq!(groups[0].paths, [path(KEEP), path(DROP)]);
    let plan = plan(&s, KEEP, DROP);
    assert_eq!(plan.links, [(path(DRAFT), 3)]);
    let changes: Vec<_> = plan.changes.iter().map(|c| (c.property.as_str(), c.kind)).collect();
    assert_eq!(changes, [("publisher", ChangeKind::Fill), ("collections", ChangeKind::Union)]);
    assert_eq!(plan.paragraphs_added, 1);
    assert!(s.vault.disk.log().is_empty(), "the preview writes nothing");

    let r = go(&s, &[plan]);
    assert_eq!((r.merged, r.links_changed, r.files_changed, r.stopped), (1, 4, 2, None));
    assert_eq!(s.vault.disk.trashed(), [DROP]);
    let kept = "---\ncitekey: smith2020\ndoi: 10.1000/x\ntitle: T\ncollections: [\"[[A]]\", \"[[B]]\"]\npublisher: P\n---\n# T\n\nShared.\n\n## Merged from smith2020a\n\nOnly in the duplicate, see [[smith2020#^x]].\n";
    assert_eq!(s.text(KEEP), kept);
    assert_eq!(
        s.text(DRAFT),
        "---\nrelated: \"[[smith2020]]\"\n---\nAs [[smith2020|Smith]] says, and ![[smith2020]]. `[[smith2020a]]` in code stays.\n"
    );
    assert_eq!(s.text("Drafts/other.md"), "No links here.");
}

#[test]
fn the_preview_and_the_result_are_said_in_words() {
    let s = pair();
    let plan = plan(&s, KEEP, DROP);
    assert_eq!(
        in_english(|| plan.preview()),
        [
            "3 links in 1 note will point to smith2020.",
            "publisher: fills in P",
            "collections: adds [[B]]",
            "1 paragraph only it has goes under \"Merged from smith2020a\".",
            "Citations written as [@smith2020a] in your drafts aren't changed.",
            "smith2020a moves to the trash.",
        ]
    );
    let r = go(&s, &[plan]);
    let said = in_english(|| r.message(&path(KEEP)));
    assert_eq!(said, "Merged 1 note into smith2020; 4 links in 2 notes now point to it.");
    let one = MergeOutcome { links_changed: 1, files_changed: 1, ..r.clone() };
    let said = in_english(|| one.message(&path(KEEP)));
    assert_eq!(said, "Merged 1 note into smith2020; 1 link in 1 note now points to it.");
    let none = MergeOutcome { links_changed: 0, files_changed: 0, ..r };
    assert_eq!(in_english(|| none.message(&path(KEEP))), "Merged 1 note into smith2020.");
}

#[test]
fn a_merge_refuses_when_a_note_is_gone_since_the_preview() {
    for gone in [KEEP, DROP] {
        let s = pair();
        let plan = plan(&s, KEEP, DROP);
        s.vault.disk.remove(gone);
        let before = s.everything();
        let r = go(&s, &[plan]);
        assert_eq!((r.merged, r.stopped), (0, Some(LibraryError::NotFound(path(gone)))));
        assert_eq!(s.everything(), before);
    }
}

#[test]
fn a_markdown_link_to_a_name_with_parentheses_follows() {
    let drop = "References/Smith (2020).md";
    let s = with(&[
        (KEEP, "---\ncitekey: smith2020\n---\n"),
        (drop, "---\ncitekey: smith2020b\n---\n"),
        (DRAFT, "See [Smith](References/Smith%20(2020).md).\n"),
    ]);
    let plan = plan(&s, KEEP, drop);
    assert_eq!(plan.links, [(path(DRAFT), 1)]);
    let r = go(&s, &[plan]);
    assert_eq!((r.links_changed, r.files_changed, r.stopped), (1, 1, None));
    assert_eq!(s.text(DRAFT), "See [Smith](smith2020.md).\n");
}

#[test]
fn the_other_note_is_read_again_and_a_change_since_the_preview_stops_the_merge() {
    let files =
        [("References/a.md", "---\ncitekey: a\n---\nBody.\n"), ("References/b.md", "---\ncitekey: b\n---\nBody.\n")];
    let s = with(&files);
    // The index is late: what counts is the file.
    s.vault.freeze_index();
    s.vault.disk.put("References/b.md", "---\ncitekey: b\npublisher: P\n---\nBody.\n");
    let r = go(&s, &[plan(&s, "References/a.md", "References/b.md")]);
    assert_eq!((r.stopped, s.prop("References/a.md", "publisher").as_deref()), (None, Some("P")));

    let s = with(&files);
    let plan = plan(&s, "References/a.md", "References/b.md");
    s.vault.disk.put("References/b.md", "---\ncitekey: b\npublisher: Q\n---\nBody.\n");
    let before = s.everything();
    let why = in_english(|| go(&s, &[plan]).stopped.unwrap().to_string());
    assert_eq!(why, "b changed since the preview. Nothing was merged; review the merge again.");
    assert_eq!(s.everything(), before);
}

fn three() -> Setup {
    with(&[
        ("References/a.md", "---\ncitekey: a\n---\nBody.\n"),
        ("References/b.md", "---\ncitekey: b\n---\nBody.\n"),
        ("References/c.md", "---\ncitekey: c\n---\nSee [[b]].\n"),
    ])
}

fn three_plans(s: &Setup) -> [MergePlan; 2] {
    ["References/b.md", "References/c.md"].map(|drop| plan(s, "References/a.md", drop))
}

#[test]
fn a_link_one_duplicate_gains_from_the_first_merge_does_not_stop_the_second() {
    let s = three();
    let r = go(&s, &three_plans(&s));
    assert_eq!((r.merged, r.stopped), (2, None));
    assert_eq!(s.vault.disk.trashed(), ["References/b.md", "References/c.md"]);
    assert!(s.text("References/a.md").contains("See [[a]]."));
}

/// The plugin takes its own rewriting of a link for the whole change, and trashes the edit unseen.
#[test]
fn an_edit_of_the_second_duplicate_is_not_hidden_by_the_link_the_first_merge_changes_in_it() {
    let s = three();
    let plans = three_plans(&s);
    s.vault.disk.put("References/c.md", "---\ncitekey: c\n---\nSee [[b]].\n\nA thought since.\n");
    let r = in_english(|| go(&s, &plans));
    assert_eq!((r.merged, r.stopped.is_some()), (1, true));
    assert_eq!(s.text("References/c.md"), "---\ncitekey: c\n---\nSee [[a]].\n\nA thought since.\n");
    let said = in_english(|| r.message(&path("References/a.md")));
    assert!(said.starts_with("Merge stopped after 1 of 2. c changed since the preview."), "{said}");
}

#[test]
fn a_note_is_never_merged_into_itself() {
    let s = pair();
    assert!(plan_merge(&s.library, &path(KEEP), &path("References/Smith2020.md")).is_err());
    let itself = MergePlan { drop: path(KEEP), drop_text: s.text(KEEP), ..plan(&s, KEEP, DROP) };
    let before = s.everything();
    assert!(go(&s, &[itself]).stopped.is_some());
    assert_eq!(s.everything(), before);
}
