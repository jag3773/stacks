//! Every nasty value on every nasty note: it reads back, and no line of another key moves.

use logic::front::{PropertyValue, front_matter_problem, properties, remove_property, rename_property, set_property};

const TEXTS: &[&str] = &[
    "",
    " ",
    "x",
    " x ",
    "Title: sub",
    "a:",
    ":",
    "#tag",
    "a # b",
    "a#b",
    "[[link]]",
    "[[a|b]], c",
    "[",
    "]",
    "{}",
    ",",
    "a, b",
    "- x",
    "-",
    "?",
    "*a",
    "&a",
    "!t",
    "%d",
    "@h",
    "`",
    "|",
    ">-",
    "'",
    "\"",
    "it's \"so\"",
    "\\",
    "\\n",
    "true",
    "FALSE",
    "null",
    "~",
    "yes",
    "2020",
    "-1",
    "007",
    "1.10",
    "1e3",
    "12:30",
    "2026-01-31",
    ".nan",
    "---",
    "...",
    "--- x",
    "one\ntwo",
    "one\ntwo\n",
    "one\n\n\n",
    "\none",
    " one\ntwo",
    "one\n  \ntwo",
    "one\n---\ntwo: 3\n",
    "one\r\ntwo",
    "\ta\n\tb",
    "a\tb",
    "Émile 🦀",
    "\u{a0}x",
    "\u{2028}",
    "\u{feff}",
    "\u{1}\u{7f}\u{85}",
    "\u{fffe}",
    "x ",
    "https://a.org/?q=a:b#c",
    "<<",
    "=",
    "k: v",
];

/// What the entry of `k` is, with the comments that may follow it.
const ENTRIES: &[&str] = &[
    "",
    "k:\n",
    "k: # c\n",
    "k: x\n",
    "k:    x   # c\n",
    "k: \"x # y\" # c\n",
    "k: 'it''s'\n",
    "\"k\": 1\n",
    "k : 1\n",
    "k: x\n  y\n",
    "k:\n  x\n",
    "k: |\n  one\n\n  # two\n",
    "k: |+ # c\n  one\n\n",
    "k: >-\n    one\n  # c\n",
    "k: |\n",
    "k: []\n",
    "k: [x, \"y, z\"] # c\n",
    "k: [\n  x, # d\n  'y',\n] # c\n",
    "k: [[Ada]]\n",
    "k: [[a], {b: 1}]\n",
    "k:\n- x\n- y # c\n",
    "k: # c\n  # d\n  - x\n\n  # e\n  -\n  - \"y\"\n  # f\n",
    "k:\n    - - a\n    - b: 1\n      c: |\n        - z\n",
    "k:\n  a: 1\n  b:\n    - 2\n",
    "k: {a: 1}\n",
    "k: !!str 12\n",
    "k: 2020\n",
    "k:\n  - 2020\n  - 2021\n",
];

const AROUND: &[(&str, &str)] = &[
    ("---\n", "---\nbody\n"),
    ("---\n# top\na:  'x'  # c\nb:\n  - 1\n", "c: |\n  k: not me\n\n# end\n---\n# T\n\nk: body\n"),
    ("\u{feff}---  \na: [x,\n  y]\n\n", "\n# end\né: \"🦀\"\n...\nbody"),
    ("---\na: |+\n  x\n\n", "---"),
];

/// `lists`: each text inside a list too, which only one of the surroundings tries.
fn values(lists: bool) -> Vec<PropertyValue> {
    let texts = TEXTS.iter().map(|s| PropertyValue::from(*s));
    let all = PropertyValue::List(TEXTS.iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect());
    let lists = TEXTS.iter().filter(|s| lists && !s.is_empty());
    let lists = lists.map(|s| PropertyValue::List(vec!["y".into(), s.to_string(), "x".into()]));
    let others = [0., -1.5, 1e21, 123456789012345680., 1e-12].map(PropertyValue::Number);
    texts
        .chain(lists)
        .chain(others)
        .chain([
            all,
            PropertyValue::List(Vec::new()),
            PropertyValue::Null,
            PropertyValue::Bool(true),
            PropertyValue::Bool(false),
        ])
        .collect()
}

/// The notes with these surroundings: what is before the entry, the entry, what is after.
fn notes(around: usize, end: &str) -> impl Iterator<Item = [String; 3]> {
    let (before, after) = AROUND[around];
    ENTRIES.iter().map(move |entry| [before, entry, after].map(|part| part.replace('\n', end)))
}

// One test each: they run side by side.
#[test]
fn every_value_goes_in_a_short_note() {
    every_value_goes_in(0, "\n");
}

#[test]
fn every_value_goes_between_other_keys() {
    every_value_goes_in(1, "\n");
}

#[test]
fn every_value_goes_between_other_keys_in_crlf() {
    every_value_goes_in(1, "\r\n");
}

#[test]
fn every_value_goes_after_a_byte_order_mark() {
    every_value_goes_in(2, "\n");
}

#[test]
fn every_value_goes_in_a_note_without_a_body() {
    every_value_goes_in(3, "\n");
}

fn every_value_goes_in(around: usize, end: &str) {
    let values = values(around == 1);
    for parts in notes(around, end) {
        let note = parts.concat();
        assert_eq!(front_matter_problem(&note), None, "{note:?}");
        let [before, entry, after] = &parts;
        for value in &values {
            let edited = set_property(&note, "k", value);
            let mut wanted = properties(&note);
            match wanted.iter_mut().find(|(key, _)| key == "k") {
                Some((_, old)) => *old = value.clone(),
                None => wanted.push(("k".into(), value.clone())),
            }
            assert_eq!(properties(&edited), wanted, "{value:?} on {note:?} gave {edited:?}");
            assert_eq!(set_property(&edited, "k", value), edited);
            if entry.is_empty() {
                // A new key: the note is the same without its lines.
                assert_eq!(remove_property(&edited, "k").replace(before, ""), note.replace(before, ""), "{value:?}");
            } else {
                assert!(edited.starts_with(before) && edited.ends_with(after), "{value:?} on {note:?} gave {edited:?}");
            }
            if note.contains("\r\n") {
                assert_eq!(edited.matches('\n').count(), edited.matches("\r\n").count(), "{edited:?}");
            }
        }
    }
}

#[test]
fn every_entry_can_be_removed_and_renamed() {
    let all = (0..AROUND.len()).flat_map(|around| ["\n", "\r\n"].map(|end| notes(around, end))).flatten();
    for parts in all.filter(|parts| !parts[1].is_empty()) {
        let note = parts.concat();
        let [before, _, after] = &parts;
        let mut wanted = properties(&note);
        let renamed = rename_property(&note, "k", "a: b");
        assert!(renamed.starts_with(before) && renamed.ends_with(after) && renamed != note);
        wanted.iter_mut().filter(|(key, _)| key == "k").for_each(|(key, _)| *key = "a: b".into());
        assert_eq!(properties(&renamed), wanted);
        assert_eq!(rename_property(&renamed, "a: b", "k").replace("\"k\"", "k"), note.replace("\"k\"", "k"));

        wanted.retain(|(key, _)| key != "a: b");
        let removed = remove_property(&note, "k");
        assert_eq!(properties(&removed), wanted, "{note:?} gave {removed:?}");
        if !wanted.is_empty() {
            assert!(removed.starts_with(before) && removed.ends_with(after), "{note:?} gave {removed:?}");
        }
    }
}
