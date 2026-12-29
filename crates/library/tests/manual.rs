//! References without a lookup, and what a fresh lookup would change, ported from the plugin's
//! `manual.test.ts`. What it does in the vault is in `vault/create.rs` and `vault/refresh.rs`.

use library::{
    library::Properties,
    manual::{MANUAL_TYPES, ManualInput, compare_properties, manual_reference},
    metadata::types::ReferenceData,
    traits::LibraryError,
};
use logic::front::PropertyValue;

fn form(kind: &str, title: &str, date: &str, identifier: &str) -> Result<ReferenceData, String> {
    let input = ManualInput {
        kind: kind.into(),
        title: title.into(),
        authors: "Jane Doe\nGarcía Márquez, Gabriel; {Example Church};;".into(),
        date: date.into(),
        identifier: identifier.into(),
    };
    manual_reference(&input).map_err(|e| match e {
        LibraryError::Invalid(why) => why,
        other => panic!("{other}"),
    })
}

#[test]
fn the_form_takes_names_in_any_form_a_date_or_year_and_an_optional_identifier() {
    let data = form("presentation", "  The Great   Commission ", "March 17, 2024", "978-0-14-312837-3").unwrap();
    assert_eq!((data.title.as_str(), data.kind.as_str()), ("The Great Commission", "presentation"));
    assert_eq!(data.authors, ["Jane Doe", "Gabriel García Márquez", "Example Church"]);
    assert_eq!(data.family_names, ["Doe", "García Márquez", "Example Church"]);
    assert_eq!((data.date.as_deref(), data.year), (Some("2024-03-17"), Some(2024)));
    assert_eq!(data.isbn.as_deref(), Some("9780143128373"));
    let with_id = |id| form("book", "T", "", id).unwrap();
    assert_eq!(with_id("10.1000/xyz").doi.as_deref(), Some("10.1000/xyz"));
    assert_eq!(with_id("arXiv:2303.08774").url.as_deref(), Some("https://arxiv.org/abs/2303.08774"));
    assert_eq!(form("nonsense", "T", "", "").unwrap().kind, "document");
}

#[test]
fn the_form_says_what_is_missing_or_wrong() {
    assert_eq!(form("book", " ", "", "").unwrap_err(), "Donnez un titre à la référence.");
    assert_eq!(form("book", "T", "someday", "").unwrap_err(), "« someday » n'est pas une date ni une année.");
    assert!(form("book", "T", "", "not one").unwrap_err().contains("« not one »"));
}

/// The plugin writes the number itself in `url`, which then leads nowhere.
#[test]
fn a_pubmed_number_becomes_the_address_of_its_page() {
    let url = form("article", "T", "", "PMID: 12345").unwrap().url;
    assert_eq!(url.as_deref(), Some("https://pubmed.ncbi.nlm.nih.gov/12345/"));
}

#[test]
fn every_type_offered_is_one_of_the_format() {
    assert_eq!(MANUAL_TYPES.len(), 13);
    assert_eq!(MANUAL_TYPES[0].0, "book");
}

#[test]
fn equal_values_in_another_form_and_fields_not_asked_for_are_no_change() {
    let text = PropertyValue::from;
    let current = Properties::from(vec![("year".into(), text("2016")), ("status".into(), text("x"))]);
    let proposed = Properties::from(vec![
        ("year".into(), PropertyValue::Number(2016.)),
        ("status".into(), text("y")),
        ("title".into(), text("T")),
    ]);
    let changes = compare_properties(&current, &proposed, &[("year", "Year"), ("title", "Title")]);
    assert_eq!(changes.iter().map(|c| c.property.as_str()).collect::<Vec<_>>(), ["title"]);
    assert!(changes[0].fills);
}
