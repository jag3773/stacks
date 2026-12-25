//! What a clipper's own properties say: the pure cases of `scholarly.test.ts` and `vault.test.ts`.

use library::{inbox::*, library::Properties, metadata::types::ReferenceData, properties::PropertyNames};

fn clip(yaml: &str, fallback: &str) -> ReferenceData {
    let p = Properties::of(&format!("---\n{yaml}\n---\n")).unwrap();
    from_clip(&p, &PropertyNames::default(), fallback)
}

#[test]
fn the_title_author_date_and_description_of_a_clip_are_read() {
    let c = clip(
        "title: On Silos\nsource: https://blog.example/silos\nauthor: [\"[[Jane Amberg]]\"]\npublished: 2025-03-01\n\
         created: 2025-03-02\ndescription: Why silos form.\ntags: [clippings]",
        "fallback",
    );
    assert_eq!((c.title.as_str(), &c.authors[..]), ("On Silos", &["Jane Amberg".to_string()][..]));
    assert_eq!((c.date.as_deref(), c.year), (Some("2025-03-01"), Some(2025)));
    assert_eq!(c.abstract_text.as_deref(), Some("Why silos form."));
    assert_eq!((c.kind.as_str(), &c.family_names[..]), ("webpage", &["Amberg".to_string()][..]));
}

#[test]
fn authors_are_read_from_lists_links_with_aliases_or_a_plain_name() {
    let authors = |yaml: &str| clip(yaml, "x").authors;
    assert_eq!(authors("author: [\"[[Andy Weir|Weir]]\", Jo March]"), ["Andy Weir", "Jo March"]);
    assert_eq!(authors("author: \"[[A One]], [[B Two]]\""), ["A One", "B Two"]);
    assert_eq!(authors("author: Plain Name"), ["Plain Name"]);
    assert_eq!(authors("authors: []\nauthor:\ncreator: Third One"), ["Third One"]);
    assert_eq!(clip("published: 2021-05-04", "x").date.as_deref(), Some("2021-05-04"));
    assert_eq!(clip("published: 2021", "x").date.as_deref(), Some("2021"));
    assert_eq!(clip("mine: x", "Fallback").title, "Fallback");
}

#[test]
fn the_clip_fills_what_a_thinner_lookup_lacks_and_the_lookup_s_values_win() {
    let page = ReferenceData {
        kind: "webpage".into(),
        title: "On Silos | Blog".into(),
        abstract_text: Some("Why silos…".into()),
        source: "web page".into(),
        ..ReferenceData::default()
    };
    let c = clip(
        "title: On Silos\nauthor: Jane Amberg\npublished: March 1, 2025\ndescription: Why silos form, and how to fix them.",
        "x",
    );
    let r = fill_from_clip(page.clone(), &c);
    assert_eq!((r.title.as_str(), &r.authors[..]), ("On Silos | Blog", &["Jane Amberg".to_string()][..]));
    assert_eq!(r.date.as_deref(), Some("2025-03-01"));
    assert_eq!(r.abstract_text.as_deref(), Some("Why silos form, and how to fix them."));
    let whole = ReferenceData { abstract_text: Some("A complete abstract.".into()), ..page };
    assert_eq!(fill_from_clip(whole, &c).abstract_text.as_deref(), Some("A complete abstract."));
}
