//! What a base says about the library it shows: its properties, their names and its folder.

use logic::base::{base_display_names, base_folder, base_property_names, note_property, parse_base};

use super::GUIDE_BASE;

fn names(yaml: &str) -> Vec<String> {
    base_property_names(&parse_base(yaml).unwrap())
}

/// The folder a base with these filters requires.
fn folder(filters: &str) -> Option<String> {
    base_folder(&parse_base(&format!("filters: {filters}")).unwrap()).map(|f| f.as_str().to_string())
}

fn in_folder(name: &str) -> Option<String> {
    Some(name.to_string())
}

#[test]
fn reads_property_names_from_properties_columns_groupings_sorts_and_filters() {
    let mut found = names(GUIDE_BASE);
    found.sort();
    assert_eq!(found, ["added", "authors", "citekey", "status", "type", "year"]);
}

#[test]
fn note_prefixes_are_removed_and_other_ids_are_skipped() {
    let yaml = r#"
properties: {note.Author: {}, file.name: {}, formula.x: {}}
views:
  - type: table
    order: [note.Date Published, file.mtime, this.file]
    sort: [{property: note.rating}]
filters:
  or:
    - 'note["Item Type"] == "book"'
    - 'note.Status != "done"'
    - not: ["file.ext == 'pdf'"]
"#;
    assert_eq!(names(yaml), ["Author", "Date Published", "rating", "Item Type", "Status"]);
    assert_eq!(note_property("formula.x"), None);
    assert_eq!(note_property("note."), None);
}

#[test]
fn formulas_name_the_properties_they_read() {
    let yaml =
        "formulas:\n  a: 'if(note.price > 2 && pub-year >= 3, note[\"Shelf mark\"], \"note.fake == 1\")'\n  b: 5\n";
    assert_eq!(names(yaml), ["price", "pub-year", "Shelf mark"]);
}

#[test]
fn display_names_are_those_of_notes() {
    let yaml = "properties:\n  note.a: {displayName: ' Title '}\n  b: {displayName: ' '}\n  c: {displayName: 3}\n  \
                formula.d: {displayName: File}\n  e: x\n";
    assert_eq!(base_display_names(&parse_base(yaml).unwrap()), [("a".to_string(), "Title".to_string())]);
}

#[test]
fn finds_the_folder_of_the_base() {
    assert_eq!(base_folder(&parse_base(GUIDE_BASE).unwrap()).unwrap().as_str(), "References");
    assert_eq!(base_folder(&parse_base("{}").unwrap()), None);
    assert_eq!(folder(r#"'file.inFolder("A") && file.ext == "md"'"#), in_folder("A"));
    assert_eq!(folder(r#"{and: ['file.inFolder("A")', 'file.inFolder("A/B")']}"#), in_folder("A/B"));
    assert_eq!(folder(r#"{and: ['file.inFolder("A")', 'file.inFolder("C")']}"#), None, "conflicting folders");
    assert_eq!(folder(r#"'((file.inFolder("/A//B/")))'"#), in_folder("A/B"));
    assert_eq!(folder(r#"'file.inFolder("/")'"#), None, "the whole vault is no folder");
}

#[test]
fn a_folder_beside_an_unknown_expression_is_still_required() {
    assert_eq!(folder(r#"'file.inFolder("A") && file.size > now()'"#), in_folder("A"));
}

#[test]
fn negated_or_alternative_folders_are_not_destinations() {
    for filters in [
        r#"{not: ['file.inFolder("Archive")']}"#,
        r#"'!file.inFolder("Archive")'"#,
        r#"{or: ['file.inFolder("A")', "file.inFolder('B/C')"]}"#,
        r#"'file.inFolder("A") || file.hasTag("x")'"#,
        r#"{or: ['file.inFolder("A")', 'file.inFolder("A/B")']}"#,
        r#"{or: ['file.inFolder("A")', 'type == "book"']}"#,
    ] {
        assert_eq!(folder(filters), None, "{filters}");
    }
    assert_eq!(folder(r#"{and: ['file.inFolder("Lib")', {not: ['file.inFolder("Lib/Archive")']}]}"#), in_folder("Lib"));
    let every = r#"{or: ['file.inFolder("Lib") && x == 1', 'file.inFolder("Lib") && y == 2']}"#;
    assert_eq!(folder(every), in_folder("Lib"), "required by every alternative");
}

#[test]
fn folder_literals_keep_apostrophes_and_escaped_quotes() {
    let folder = |expr: &str| folder(&serde_json::to_string(expr).unwrap());
    assert_eq!(folder(r#"file.inFolder("Reader's Library")"#), in_folder("Reader's Library"));
    assert_eq!(folder(r"file.inFolder('Reader\'s Library')"), in_folder("Reader's Library"));
    assert_eq!(folder(r#"file.inFolder("Say \"hi\"")"#), in_folder("Say \"hi\""));
    assert_eq!(folder(r#"file.inFolder("A && B") && file.ext == "md""#), in_folder("A && B"));
    let yaml = serde_json::json!({ "filters": r#"note["Reader's Status"] == "x" && file.hasProperty("it's")"# });
    assert_eq!(names(&yaml.to_string()), ["Reader's Status", "it's"]);
}
