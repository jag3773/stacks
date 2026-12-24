//! Batch actions, ported from the plugin's `batch.test.ts`. Its cases on the library's base are in
//! `settings_base.rs` or belong to the base's writer; those on the network belong to `network`.

mod common;

use std::cell::{Cell, RefCell};

use common::{path, run};
use library::{
    batch::{
        Batch, BatchAction, BatchProperties, apply_to_properties, collection_link, describe_result, link_target,
        linked_from, linking_to, plan_batch, property_skip_reason, run_batch, same_link_target,
    },
    library::Properties,
    traits::LibraryError,
};
use logic::front::PropertyValue;

const PROPS: BatchProperties = BatchProperties { status: "status", collections: "collections" };

fn list(items: &[&str]) -> PropertyValue {
    PropertyValue::List(items.iter().map(|s| s.to_string()).collect())
}

fn one(key: &str, value: PropertyValue) -> Properties {
    Properties::from(vec![(key.to_string(), value)])
}

fn add(link: &str) -> BatchAction {
    BatchAction::AddCollection(link.into())
}

fn remove(link: &str) -> BatchAction {
    BatchAction::RemoveCollection(link.into())
}

fn apply(p: &mut Properties, action: &BatchAction) -> bool {
    apply_to_properties(p, action, &PROPS, &same_link_target)
}

fn reason(p: &Properties, action: &BatchAction) -> Option<String> {
    property_skip_reason(p, action, &PROPS, &same_link_target)
}

#[test]
fn collection_input_becomes_one_link_and_keeps_an_alias() {
    assert_eq!(collection_link("Climate"), "[[Climate]]");
    assert_eq!(collection_link(" [[Climate]] "), "[[Climate]]");
    assert_eq!(collection_link("[[Topics/Climate|Climate]]"), "[[Topics/Climate|Climate]]");
    assert_eq!((collection_link("  "), collection_link("[[]]")), (String::new(), String::new()));
}

#[test]
fn links_are_compared_without_alias_heading_folder_and_case() {
    assert_eq!(link_target("[[Topics/Climate|Weather]]"), "Topics/Climate");
    assert_eq!(link_target("[[Climate#Notes]]"), "Climate");
    assert_eq!(link_target(" [[Climate.MD]]"), "Climate");
    assert!(same_link_target("[[Topics/Climate|x]]", "[[climate]]"));
    assert!(!same_link_target("[[Climate]]", "[[Climate change]]"));
    assert!(!same_link_target("", ""));
}

#[test]
fn set_status_changes_only_a_different_status() {
    let mut p = one("status", "queued".into());
    let reading = BatchAction::Status("reading".into());
    assert!(apply(&mut p, &reading));
    assert_eq!(p.get("status"), &"reading".into());
    assert!(!apply(&mut p, &reading));
    assert_eq!(reason(&p, &reading).as_deref(), Some("déjà « reading »"));
    assert_eq!(reason(&p, &BatchAction::Status("processed".into())), None);
}

#[test]
fn adding_a_collection_appends_a_link_once_to_a_list_or_a_single_value() {
    let climate = add("[[Climate]]");
    let mut empty = Properties::default();
    assert!(apply(&mut empty, &climate));
    assert_eq!(empty.get("collections"), &list(&["[[Climate]]"]));
    let mut single = one("collections", "[[Energy]]".into());
    assert!(apply(&mut single, &climate));
    assert_eq!(single.get("collections"), &list(&["[[Energy]]", "[[Climate]]"]));
    let mut present = one("collections", list(&["[[Topics/Climate|Climate]]"]));
    assert!(!apply(&mut present, &climate));
    assert_eq!(present.get("collections"), &list(&["[[Topics/Climate|Climate]]"]));
    assert_eq!(reason(&present, &climate).as_deref(), Some("déjà dans Climate"));
}

#[test]
fn removing_a_collection_drops_every_link_to_it_and_keeps_the_rest() {
    let mut p = one("collections", list(&["[[Climate]]", "[[Energy]]", "[[climate|again]]"]));
    let climate = remove("[[Climate]]");
    assert!(apply(&mut p, &climate));
    assert_eq!(p.get("collections"), &list(&["[[Energy]]"]));
    assert_eq!(reason(&p, &climate).as_deref(), Some("pas dans Climate"));
    assert_eq!(reason(&Properties::default(), &climate).as_deref(), Some("pas dans Climate"));
}

#[test]
fn a_comparison_of_ones_own_decides_which_links_are_the_same() {
    let mut p = one("collections", list(&["[[A/Climate]]"]));
    assert!(apply_to_properties(&mut p, &add("[[B/Climate]]"), &PROPS, &|_: &str, _: &str| false));
    assert_eq!(p.get("collections").items().len(), 2);
}

#[test]
fn custom_property_names_are_used() {
    let names = BatchProperties { status: "Reading status", collections: "topics" };
    let mut p = Properties::default();
    apply_to_properties(&mut p, &BatchAction::Status("reading".into()), &names, &same_link_target);
    apply_to_properties(&mut p, &add("[[X]]"), &names, &same_link_target);
    let wanted = vec![("Reading status".into(), "reading".into()), ("topics".into(), list(&["[[X]]"]))];
    assert_eq!(p, Properties::from(wanted));
}

#[test]
fn a_plan_tells_the_items_to_process_from_those_left_alone() {
    let plan = plan_batch(vec![1, 2, 3, 4], |n| (n % 2 == 0).then(|| "even".to_string()));
    assert_eq!(plan.todo().copied().collect::<Vec<_>>(), [1, 3]);
    let skipped: Vec<_> = plan.skipped().map(|(n, why)| (*n, why)).collect();
    assert_eq!(skipped, [(2, "even"), (4, "even")]);
    assert_eq!(plan.items.len(), 4);
}

#[test]
fn a_batch_records_each_items_error_and_carries_on() {
    let seen = RefCell::new(Vec::new());
    let work = async |n| if n == 2 { Err(LibraryError::Io("broken".into())) } else { Ok(n == 1) };
    let r = run(run_batch(vec![1, 2, 3], work, || false, |done, total, _| seen.borrow_mut().push((done, total))));
    assert_eq!((r.changed.as_slice(), r.unchanged.as_slice()), ([1].as_slice(), [3].as_slice()));
    assert_eq!(r.failed, [(2, LibraryError::Io("broken".into()))]);
    assert_eq!(seen.into_inner(), [(1, 3), (2, 3), (3, 3)]);
    assert_eq!(describe_result(&r), "1 modifié(s), 1 inchangé(s), 1 en échec.");
    let english = logic::lang::in_english(|| describe_result(&r));
    assert_eq!(english, "1 changed, 1 unchanged, 1 failed.");
}

#[test]
fn a_cancelled_batch_stops_before_the_next_item_and_lists_what_was_not_done() {
    let stop = Cell::new(false);
    let work = async |n| {
        stop.set(n == 2);
        Ok(true)
    };
    let r: Batch<i32> = run(run_batch(vec![1, 2, 3, 4], work, || stop.get(), |_, _, _| {}));
    assert_eq!((r.changed.as_slice(), r.not_run.as_slice()), ([1, 2].as_slice(), [3, 4].as_slice()));
    assert!(r.cancelled);
    assert!(logic::lang::in_english(|| describe_result(&r)).contains("cancelled with 2 not done"));
}

#[test]
fn a_stopped_library_stops_the_batch() {
    let work = async |n| if n == 2 { Err(LibraryError::Cancelled) } else { Ok(true) };
    let r = run(run_batch(vec![1, 2, 3], work, || false, |_, _, _| {}));
    assert_eq!((r.changed.as_slice(), r.not_run.as_slice()), ([1].as_slice(), [2, 3].as_slice()));
    assert!(r.failed.is_empty() && r.cancelled);
}

#[test]
fn scopes_come_from_the_links_a_note_has_and_receives() {
    let links = [
        ("Climate.md", "References/a.md"),
        ("Climate.md", "References/b.md"),
        ("Climate.md", "References/b.md"),
        ("References/c.md", "Climate.md"),
        ("References/c.md", "Energy.md"),
        ("References/a.md", "Climate.md"),
        ("References/d.md", "Energy.md"),
        ("Climate.md", "Climate.md"),
    ]
    .map(|(from, to)| (path(from), path(to)));
    let climate = path("Climate.md");
    assert_eq!(linked_from(&links, &climate), ["References/a.md", "References/b.md", "Climate.md"].map(path));
    assert_eq!(linking_to(&links, &climate), ["References/a.md", "References/c.md"].map(path));
    assert!(linked_from(&links, &path("Nowhere.md")).is_empty());
}
