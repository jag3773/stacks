//! Editing one property: what changes, what stays, and what is refused.

use logic::front::{
    PropertyValue, front_matter_problem, get_property, properties, read_problem, remove_property, set_property,
};

fn list(items: &[&str]) -> PropertyValue {
    PropertyValue::List(items.iter().map(|s| s.to_string()).collect())
}

/// Sets `k` in a note made of these lines, and checks the lines it becomes and the value read back.
#[track_caller]
fn becomes(old: &str, value: impl Into<PropertyValue>, new: &str) {
    let value = value.into();
    let note = |lines: &str| format!("---\nz: 1 # last letter first\n{lines}a:   'x'\n---\n# Title  \n\nk: body\n");
    let edited = set_property(&note(old), "k", &value);
    assert_eq!(edited, note(new));
    assert_eq!(get_property(&edited, "k"), Some(value));
}

#[test]
fn set_changes_only_its_key() {
    let note = "---\r\n# about\r\nz:  1\r\nyear: 2019   # printed\r\n\r\na: 'x'  \r\n---\r\nyear: 1\r\n\n";
    let edited = set_property(note, "year", &PropertyValue::Number(2020.));
    assert_eq!(edited, note.replace("2019", "2020"));
}

#[test]
fn set_adds_block_when_absent() {
    let year = PropertyValue::Number(2020.);
    for (note, new) in [
        ("", "---\nyear: 2020\n---\n"),
        ("# Emma\n", "---\nyear: 2020\n---\n# Emma\n"),
        ("# Emma\r\nx\n", "---\r\nyear: 2020\r\n---\r\n# Emma\r\nx\n"),
        ("\u{feff}# Emma", "\u{feff}---\nyear: 2020\n---\n# Emma"),
        ("---\n---\nx", "---\nyear: 2020\n---\nx"),
        ("---\n# only a comment\n---\nx", "---\n# only a comment\nyear: 2020\n---\nx"),
    ] {
        assert_eq!(set_property(note, "year", &year), new);
    }
}

#[test]
fn set_appends_new_key_at_end() {
    let note = "---\nb: 1\n# why\n---\nx\n";
    assert_eq!(set_property(note, "a", &"y".into()), "---\nb: 1\n# why\na: y\n---\nx\n");
    assert_eq!(set_property(note, "a", &PropertyValue::Null), "---\nb: 1\n# why\na:\n---\nx\n");
    let links = list(&["[[Ada]]", "Bob"]);
    assert_eq!(set_property(note, "a", &links), "---\nb: 1\n# why\na:\n  - \"[[Ada]]\"\n  - Bob\n---\nx\n");
    // The keys of this block are all two spaces in.
    let indented = "---\n  b: 1\n---\n";
    assert_eq!(set_property(indented, "a", &list(&["x"])), "---\n  b: 1\n  a:\n    - x\n---\n");
}

#[test]
fn list_keeps_block_style() {
    becomes("k:\n  - x\n", list(&["x", "y"]), "k:\n  - x\n  - y\n");
    becomes("k:\n- x\n- 'y'\n", list(&["w", "y"]), "k:\n- w\n- 'y'\n");
    becomes(
        "k: # who\n    - x # one\n    # about y\n    -   y\n",
        list(&["z", "y"]),
        "k: # who\n    - z # one\n    # about y\n    -   y\n",
    );
    becomes("k: # who\n  # all\n  - x\n  - y\n", list(&["y"]), "k: # who\n  # all\n  - y\n");
    becomes("k:\n\n  - x\n  -\n  - y\n", list(&["y", "x", "n"]), "k:\n\n  - y\n  - x\n  - n\n");
    becomes("k: # c\n  - x\n", list(&[]), "k: [] # c\n");
    // An item that is itself a list, a map or a text of several lines moves in one piece.
    becomes(
        "k:\n  - - a\n    - b\n  - c: 1\n    d: 2\n  - |\n    # t\n",
        list(&["c: 1, d: 2", "e", "# t\n"]),
        "k:\n  - c: 1\n    d: 2\n  - e\n  - |\n    # t\n",
    );
    // Years written as numbers are joined by a number.
    becomes("k:\n  - 2020\n", list(&["2020", "2021"]), "k:\n  - 2020\n  - 2021\n");
    becomes("k:\n  - x\n", list(&["x", "2021"]), "k:\n  - x\n  - \"2021\"\n");
}

#[test]
fn list_keeps_flow_style() {
    becomes("k: [x, \"y, z\"] # c\n", list(&["w", "y, z", "a, b"]), "k: [w, \"y, z\", \"a, b\"] # c\n");
    becomes("k: [ x,y ]\n", list(&["x", "y", "#t"]), "k: [ x,y,\"#t\" ]\n");
    becomes("k: []\n", list(&["x"]), "k: [x]\n");
    becomes("k: [x]\n", list(&[]), "k: []\n");
    becomes("k: [x, y, z]\n", list(&["z", "x"]), "k: [z, x]\n");
    becomes("k: [\n  x, # one\n  y\n  ] # c\n", list(&["x", "y", "z"]), "k: [\n  x, # one\n  y, z\n  ] # c\n");
    becomes("k: [x,\n    y,\n]\n", list(&["x", "y", "z"]), "k: [x,\n    y,\n    z,\n]\n");
    becomes("k:\n  [x]\n", list(&["y"]), "k:\n  [y]\n");
}

#[test]
fn a_value_changes_its_type() {
    becomes("k: x # c\n", list(&["x"]), "k: # c\n  - x\n");
    becomes("k: [[Ada]] # c\n", list(&["[[Ada]]"]), "k: # c\n  - \"[[Ada]]\"\n");
    becomes("k:\n  - x\n  - y\n# after\n", "t", "k: t\n# after\n");
    becomes("k: [x, y] # c\n", PropertyValue::Bool(true), "k: true # c\n");
    becomes("k: x # c\n", PropertyValue::Null, "k: # c\n");
    becomes("k: # c\n", "x", "k: x # c\n");
    becomes("k: \n", "x", "k: x\n");
    becomes("k:\n  \"x # y\" # c\n", "z", "k: z # c\n");
    becomes("k:   \"a \\\" # b\"   # c\n", "z", "k:   z   # c\n");
    becomes("k: 'it''s' # c\n", "z", "k: z # c\n");
    becomes("k: !!str 1\n", "z", "k: z\n");
}

#[test]
fn a_block_text_is_replaced_whole() {
    for old in
        ["k: |\n  one\n\n  # two\n", "k: >-\n  one\n  two\n", "k: |2-\n    one\n", "k: x\n  y\n", "k: \"x\n  # y\"\n"]
    {
        becomes(&format!("{old}\n# after\n"), "t", "k: t\n\n# after\n");
    }
    becomes("k: | # c\n  one\n", "t", "k: t # c\n");
    becomes("k: old # c\n", "one\n\n two", "k: |- # c\n  one\n\n   two\n");
    becomes("k: old\n", "one: 1\n---\n", "k: |\n  one: 1\n  ---\n");
    // Under `|` this comment would join the text.
    becomes("k: old\n  # c\n", "one\ntwo", "k: \"one\\ntwo\"\n  # c\n");
}

#[test]
fn a_nested_map_is_replaced_whole() {
    becomes("k:\n  b: 1\n  c:\n    - 2\n  # in\n\n", "t", "k: t\n  # in\n\n");
    becomes("k: {b: 1,\n  c: 2} # c\n", list(&["x"]), "k: # c\n  - x\n");
    // Its text is how the map reads: giving it back changes nothing.
    becomes("k:\n  b: 1\n", "b: 1", "k:\n  b: 1\n");
}

#[test]
fn values_that_need_quotes_get_them() {
    for text in [
        "Title: sub",
        "ends:",
        "a #b",
        "#tag",
        "[[link]]",
        "[x]",
        "{x}",
        "- x",
        "? x",
        "*x",
        "&x",
        "!x",
        "%x",
        "@x",
        "`x`",
        "|",
        ">",
        "'x'",
        "\"x\"",
        "true",
        "No",
        "null",
        "~",
        "",
        " x",
        "x ",
        "2020",
        "007",
        "1_000",
        "1e3",
        ".5",
        "0x1F",
        "12:30",
        "+5",
        ".inf",
        "-.INF",
        "tab\tin",
        "\n",
        "one\r\ntwo",
        " one\ntwo",
        "\u{85}x",
        "x\u{feff}",
        "a\\b: \"c\"",
    ] {
        let edited = set_property("---\na: 1\n---\n", "k", &text.into());
        let line = edited.lines().nth(2).unwrap();
        assert!(line.starts_with("k: \"") && line.ends_with('"'), "{text:?} gave {line}");
        assert_eq!(get_property(&edited, "k"), Some(text.into()));
    }
    for text in [
        "2026-01-31",
        "2026-01-31T10:00:00",
        "Émile Zola",
        "it's",
        "10.1000/182",
        "https://a.org/b#c",
        "a, b",
        "x [y]",
        "1st",
    ] {
        assert_eq!(set_property("---\na: 1\n---\n", "k", &text.into()), format!("---\na: 1\nk: {text}\n---\n"));
    }
}

#[test]
fn numbers_read_back_as_numbers() {
    for (n, text) in [
        (1.5, "1.5"),
        (-3., "-3"),
        (9780306406157., "9780306406157"),
        (1e20, "1.0e+20"),
        (1.5e-9, "0.0000000015"),
        (f64::INFINITY, ".inf"),
        (f64::MAX, "1.7976931348623157e+308"),
        (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
    ] {
        becomes("k: x\n", PropertyValue::Number(n), &format!("k: {text}\n"));
    }
    let nan = set_property("", "k", &PropertyValue::Number(f64::NAN));
    assert_eq!(nan, "---\nk: .nan\n---\n");
    assert_eq!(set_property(&nan, "k", &PropertyValue::Number(f64::NAN)), nan);
}

#[test]
fn bom_and_tabs_survive() {
    let note = "\u{feff}---\r\ntitle:\tx\t# c\r\nb: 1\t\r\n---\r\n\tbody";
    assert_eq!(set_property(note, "title", &"y".into()), note.replace("\tx\t", "\ty\t"));
    let added = set_property(note, "tags", &list(&["a"]));
    assert_eq!(added, note.replace("1\t\r\n", "1\t\r\ntags:\r\n  - a\r\n"));
    assert_eq!(remove_property(&added, "tags"), note);
}

#[test]
fn a_crlf_note_gets_crlf_lines() {
    let note = "---\r\nk: x\r\n---\r\nbody\r\n";
    for value in [list(&["a", "b"]), "one\n\ntwo".into(), "t".into(), PropertyValue::Null] {
        for key in ["k", "new"] {
            let edited = set_property(note, key, &value);
            assert_eq!(get_property(&edited, key), Some(value.clone()));
            assert_eq!(edited.matches('\n').count(), edited.matches("\r\n").count(), "{edited:?}");
        }
    }
}

/// `note` cannot be edited: a reason is given, and every edit returns it as it is.
#[track_caller]
fn refused(note: &str) {
    assert!(front_matter_problem(note).is_some(), "{note:?}");
    for key in ["a", "k"] {
        assert_eq!(set_property(note, key, &"new".into()), note);
        assert_eq!(remove_property(note, key), note);
        assert_eq!(logic::front::rename_property(note, key, "other"), note);
    }
}

#[test]
fn duplicate_keys_reported_not_edited() {
    refused("---\na: 1\nb: 2\na: 3\n---\n");
    refused("---\na: 1\n\"a\": 3\n---\n");
    assert!(front_matter_problem("---\nab: 1\nab: 3\n---\n").unwrap().contains("`ab`"));
}

#[test]
fn unclosed_block_reported_not_edited() {
    refused("---\na: 1\n# Title\n");
    refused("\u{feff}---\r\na: 1\r\n");
    refused("---");
}

#[test]
fn a_block_that_is_not_one_key_a_line_is_refused() {
    refused("---\nk:\n\t- x\n---\n");
    refused("---\n\tk: x\n---\n");
    refused("---\nk: \"x\n---\n");
    refused("---\nTitle: a: b\n---\n");
    refused("---\n{a: 1, k: 2}\n---\n");
    refused("---\n? k\n: x\n---\n");
    refused("---\na: &x 1\nk: *x\n---\n");
    refused("---\n- a\n---\n");
    refused("---\njust text\n---\n");
    refused("---\nnull\n---\n");
}

#[test]
fn the_value_it_has_returns_the_note() {
    let note = "---\na: 'x'  # c\nb: 1.0\nc: [ x , 'y' ]\nd:\n- x\n-\ne: >\n  one\n  two\nf: [[Ada]]\ng:\nh: 007\ni: yes\n---\n";
    assert_eq!(properties(note).len(), 9);
    for (key, value) in properties(note) {
        assert_eq!(set_property(note, &key, &value), note, "{key}");
    }
    // An empty item says nothing: it is not written, nor a reason to change the list.
    assert_eq!(set_property(note, "d", &list(&["", "x"])), note);
}

/// The line named is the line of the file, and the words are not those of the parser.
#[test]
fn what_is_wrong_with_the_properties_is_said_plainly() {
    for (note, line) in [
        ("---\ntitle: \"never closed\nx: [1, 2\n---\n# Broken\n", 2),
        ("\u{feff}---\r\na: 1\r\nb: \"never closed\r\nc: 2\r\n---\r\n", 3),
    ] {
        for said in [front_matter_problem(note).unwrap(), read_problem(note).unwrap()] {
            assert!(said.contains(&format!("ligne {line},")), "{said}");
            assert!(!said.contains("scalar") && !said.contains("byte"), "{said}");
        }
    }
}
