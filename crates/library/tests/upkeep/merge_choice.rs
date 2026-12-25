//! Two notes that disagree on a property: the user chooses.

use library::{merge::MergePlan, traits::LibraryError};
use logic::lang::in_english;

use super::{
    merge::{go, plan},
    *,
};

const KEEP: &str = "References/a.md";
const DROP: &str = "References/b.md";

fn pair() -> Setup {
    with(&[
        (
            KEEP,
            "---\ncitekey: a # mine\nyear: 2020\ntitle: Quiet Harbour\nauthors: [Ada]\ntags: [x]\nmore:\n  deep: 1\n---\nA.\n",
        ),
        (
            DROP,
            "---\ncitekey: b\nyear: \"2020\"\ntitle: Quiet Harbours\nauthors: [Ada, Bo]\ntags: [y]\nmore:\n  deep: 2\n---\nA.\n",
        ),
    ])
}

/// The plan, with the other's value for these properties.
fn taking(s: &Setup, names: &[&str]) -> MergePlan {
    let mut plan = plan(s, KEEP, DROP);
    plan.take = plan.conflicts.iter().filter(|c| names.contains(&c.property.as_str())).cloned().collect();
    plan
}

#[test]
fn what_the_notes_disagree_on_is_told_and_the_kept_note_wins_unless_told_otherwise() {
    let s = pair();
    let asked = plan(&s, KEEP, DROP);
    // Neither the citekey, nor lists put together, nor the same year written in another way, nor what holds more.
    let names: Vec<_> = asked.conflicts.iter().map(|c| c.property.as_str()).collect();
    assert_eq!(names, ["title", "authors"]);
    assert_eq!(go(&s, &[asked]).stopped, None);
    assert_eq!(s.prop(KEEP, "title").as_deref(), Some("Quiet Harbour"));
    assert_eq!(s.list(KEEP, "authors"), ["Ada"]);
}

#[test]
fn a_value_chosen_in_the_other_note_replaces_that_of_the_kept_one() {
    let s = pair();
    let plan = taking(&s, &["title"]);
    let said = in_english(|| plan.preview());
    assert!(said.contains(&"title: takes Quiet Harbours in place of Quiet Harbour".to_string()), "{said:?}");
    assert_eq!(go(&s, std::slice::from_ref(&plan)).stopped, None);
    let text = s.text(KEEP);
    assert!(text.starts_with("---\ncitekey: a # mine\nyear: 2020\ntitle: Quiet Harbours\nauthors: [Ada]\n"), "{text}");
    assert_eq!(s.vault.disk.trashed(), [DROP]);
}

/// The merge stops rather than replace a value nobody saw; one it took already is not in the way.
#[test]
fn a_value_edited_since_the_choice_stops_the_merge() {
    let s = pair();
    let plan = taking(&s, &["title"]);
    let before = s.text(KEEP);
    let edited = before.replace("Quiet Harbour", "Loud Harbour");
    s.vault.disk.put(KEEP, &edited);
    assert_eq!(go(&s, std::slice::from_ref(&plan)).stopped, Some(LibraryError::Changed(path(KEEP))));
    assert_eq!(s.text(KEEP), edited);
    assert!(s.vault.disk.trashed().is_empty());
    s.vault.disk.put(KEEP, &before.replace("Quiet Harbour", "Quiet Harbours"));
    assert_eq!(go(&s, &[plan]).stopped, None);
}
