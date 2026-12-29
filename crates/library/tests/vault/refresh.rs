use library::{manual::FieldChange, traits::LibraryError};
use logic::front::PropertyValue;

use super::*;

const NOTE: &str = "---\ncitekey: k\ntitle: My Corrected Title\nisbn: \"9780143128373\"\nstatus: reading\n\
                    authors: [\"[[Norman Doidge]]\"]\n---\nbody\n";

fn fresh() -> ReferenceData {
    ReferenceData {
        kind: "book".into(),
        title: "The Brain's Way of Healing".into(),
        authors: texts(&["Norman Doidge"]),
        family_names: texts(&["Doidge"]),
        publisher: Some("Penguin".into()),
        year: Some(2016),
        isbn: Some("9780143128373".into()),
        source: "Open Library".into(),
        ..ReferenceData::default()
    }
}

#[test]
fn a_refresh_fills_empty_fields_and_only_offers_the_rest() {
    let s = with(&[("References/k.md", NOTE)]);
    let k = path("References/k.md");
    let changes = s.library.refresh_changes(&k, &fresh());
    let by = |name: &str| changes.iter().find(|c| c.property == name).unwrap();
    let mut names: Vec<&str> = changes.iter().map(|c| c.property.as_str()).collect();
    names.sort();
    assert_eq!(names, ["publisher", "title", "type", "year"]);
    assert!(!by("title").fills, "the user's title is offered, not applied");
    assert!(by("publisher").fills);
    let fills: Vec<FieldChange> = changes.iter().filter(|c| c.fills).cloned().collect();
    assert_eq!(s.library.apply_changes(&k, &fills), Ok(true));
    let after = s.text("References/k.md");
    assert!(after.starts_with(NOTE.split("---\nbody").next().unwrap()) && after.ends_with("---\nbody\n"));
    assert_eq!(s.prop("References/k.md", "publisher").as_deref(), Some("Penguin"));
    assert_eq!(s.library.apply_changes(&k, &[]), Ok(false));
}

#[test]
fn a_field_edited_since_the_review_is_not_replaced() {
    let s = with(&[("References/k.md", NOTE)]);
    let k = path("References/k.md");
    let changes = s.library.refresh_changes(&k, &fresh());
    let edited = NOTE.replace("My Corrected Title", "Better Still");
    s.vault.disk.put("References/k.md", &edited);
    assert_eq!(s.library.apply_changes(&k, &changes), Err(LibraryError::Changed(k.clone())));
    assert_eq!(s.text("References/k.md"), edited);
    let title = FieldChange { proposed: PropertyValue::from("Y"), current: text("Better Still"), ..changes[0].clone() };
    assert_eq!(s.library.apply_changes(&k, &[FieldChange { property: "title".into(), ..title }]), Ok(true));
}
