//! Which property holds each field, ported from the `matchProperties` cases of the plugin's
//! `bases.test.ts`.

use std::collections::HashSet;

use library::{
    field_map::match_properties,
    properties::{PropertyKey, PropertyKey::*, PropertyNames},
};

fn matched(available: &[&str]) -> PropertyNames {
    match_properties(&available.iter().map(|a| a.to_string()).collect::<Vec<_>>(), &[])
}

#[test]
fn fields_match_exact_names_first_then_synonyms_each_name_used_once() {
    let m = matched(&["Citation Key", "Title", "author", "date", "source", "url", "DOI", "state", "itemType"]);
    for (key, name) in [
        (Citekey, "Citation Key"),
        (Title, "Title"),
        (Authors, "author"),
        (Published, "date"),
        (Year, "year"),
        (Abstract, "abstract"),
        // The exact name wins over the synonym `source`, which is never taken as the journal.
        (Url, "url"),
        (Journal, "journal"),
        (Doi, "DOI"),
        (Status, "state"),
        (Type, "itemType"),
        // A field with no match keeps its default name.
        (Isbn, "isbn"),
    ] {
        assert_eq!(m.get(key), name);
    }
    let used: HashSet<&str> = PropertyKey::ALL.iter().map(|k| m.get(*k)).collect();
    assert_eq!(used.len(), PropertyKey::ALL.len());
}

#[test]
fn a_vault_using_source_for_the_url_gets_it_mapped_to_url() {
    let m = matched(&["title", "source", "author"]);
    assert_eq!((m.get(Url), m.get(Journal)), ("source", "journal"));
}

#[test]
fn reading_a_starter_base_back_recovers_every_custom_mapping() {
    let mut names = matched(&[]);
    for (key, name) in [
        (Title, "name"),
        (Url, "source"),
        (Doi, "digitalId"),
        (Isbn, "bookNumber"),
        (Publisher, "imprint"),
        (Attachments, "scan"),
        (Citekey, "Citation Key"),
    ] {
        names.set(key, name);
    }
    // A starter base names every property, each with the label of its field.
    let available: Vec<String> = PropertyKey::ALL.iter().map(|k| names.get(*k).to_string()).collect();
    let labels: Vec<(String, String)> =
        PropertyKey::ALL.iter().map(|k| (names.get(*k).to_string(), k.label().to_string())).collect();
    assert_eq!(match_properties(&available, &labels), names);
}

#[test]
fn web_clippers_published_and_description_properties_are_recognized() {
    let m = matched(&["title", "source", "author", "published", "created", "description", "tags"]);
    for (key, name) in [
        (Published, "published"),
        (Abstract, "description"),
        (Authors, "author"),
        (Url, "source"),
        (Added, "created"),
        // Not taken from a property that holds a full date.
        (Year, "year"),
    ] {
        assert_eq!(m.get(key), name);
    }
}
