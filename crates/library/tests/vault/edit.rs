use library::traits::LibraryError;
use logic::front::PropertyValue;

use super::*;

#[test]
fn only_the_lines_of_a_changed_property_change() {
    let note = "\u{feff}---\r\nb: 'x'  # kept\r\na: 1\r\ngone: y\r\n---\r\n body \t\r\nno end";
    let s = with(&[("n.md", note)]);
    let changed = s.library.edit_properties(&path("n.md"), |p| {
        p.set("a", PropertyValue::Number(2.));
        p.remove("gone");
        p.set("new", PropertyValue::from(vec!["[[x]]".to_string()]));
        Ok(())
    });
    assert_eq!(changed, Ok(true));
    let after = "\u{feff}---\r\nb: 'x'  # kept\r\na: 2\r\nnew:\r\n  - \"[[x]]\"\r\n---\r\n body \t\r\nno end";
    assert_eq!(s.text("n.md"), after);
}

#[test]
fn an_edit_that_changes_nothing_writes_nothing() {
    let s = with(&[("n.md", "---\na: 1\n---\n")]);
    let same = s.library.edit_properties(&path("n.md"), |p| {
        p.set("a", PropertyValue::Number(1.));
        p.set("b", PropertyValue::Null);
        Ok(())
    });
    assert_eq!(same, Ok(false));
    assert!(s.vault.disk.log().is_empty());
}

#[test]
fn a_note_saved_meanwhile_is_read_again() {
    let s = with(&[("n.md", "---\na: 1\n---\none")]);
    s.vault.after_read(|disk, p| {
        if disk.text("n.md").unwrap().ends_with("one") {
            disk.put(p.as_str(), "---\na: 1\n---\ntwo");
        }
    });
    let set = |p: &mut library::library::Properties| {
        p.set("a", PropertyValue::Number(2.));
        Ok(())
    };
    assert_eq!(s.library.edit_properties(&path("n.md"), set), Ok(true));
    assert_eq!(s.text("n.md"), "---\na: 2\n---\ntwo");
}

#[test]
fn a_note_that_keeps_changing_is_left_alone() {
    let s = with(&[("n.md", "0")]);
    s.vault.after_read(|disk, p| {
        let next = disk.text("n.md").unwrap() + "+";
        disk.put(p.as_str(), next);
    });
    let done = s.library.edit_text(&path("n.md"), |t| Ok(format!("{t} mine")));
    assert_eq!(done, Err(LibraryError::Changed(path("n.md"))));
    assert!(!s.text("n.md").contains("mine"));
}

#[test]
fn a_stopped_library_writes_nothing() {
    let s = with(&[("n.md", "a")]);
    s.library.cancel();
    assert_eq!(s.library.edit_text(&path("n.md"), |_| Ok("b".into())), Err(LibraryError::Cancelled));
    assert_eq!(s.text("n.md"), "a");
}

/// Reading the properties of a note takes as long as they are long. A clip with a description of 500 KB
/// was read again seven times for each property it was given.
#[test]
fn many_properties_are_added_to_a_long_note_in_the_time_of_a_few() {
    let long = "word ".repeat(20_000);
    let time = |many: usize| {
        let s = with(&[("References/a.md", &format!("---\nlong: {long}\n---\nx\n"))]);
        let start = std::time::Instant::now();
        let add = |p: &mut library::library::Properties| {
            (0..many).for_each(|n| p.set(&format!("p{n}"), "v".into()));
            Ok(())
        };
        s.library.edit_properties(&path("References/a.md"), add).unwrap();
        start.elapsed()
    };
    let (one, forty) = (time(1).max(time(1)), time(40));
    assert!(forty < one * 12, "{one:?} for one, {forty:?} for forty");
}

/// Added together or one after the other, they are written the same.
#[test]
fn properties_added_together_are_written_as_one_by_one() {
    let texts = [
        "",
        "x\n",
        "---\n---\nx\n",
        "---\na: 1 # why\n---\nx\n",
        "---\n# only a comment\n---\n",
        "---\r\na: 1\r\n---\r\nx\r\n",
        "\u{feff}---\na: |+\n  x\n\n---\nx\n",
        "---\n  a: 1\n  b: 2\n---\nx\n",
        "---\na: 1\n...",
        "---\n{a: 1}\n---\nx\n",
    ];
    let values: Vec<(&str, PropertyValue)> = vec![
        ("one", "two words".into()),
        ("quotes", "it's: \"so\" # yes".into()),
        ("lines", "first\n\n  second\n".into()),
        ("list", vec!["[[a]]".to_string(), String::new(), "b: c".into()].into()),
        ("none", PropertyValue::Null),
        ("no items", PropertyValue::List(Vec::new())),
        ("- odd: #key", PropertyValue::Number(2020.)),
        ("007", PropertyValue::Bool(true)),
    ];
    for text in texts {
        let add = |edits: &[&[(&str, PropertyValue)]]| {
            let s = with(&[("References/a.md", text)]);
            let done = edits.iter().try_for_each(|some| {
                let set = |p: &mut library::library::Properties| {
                    some.iter().for_each(|(name, value)| p.set(name, value.clone()));
                    Ok(())
                };
                s.library.edit_properties(&path("References/a.md"), set).map(drop)
            });
            (s.text("References/a.md"), done.is_ok())
        };
        let one_by_one: Vec<_> = values.iter().map(std::slice::from_ref).collect();
        assert_eq!(add(&[&values]), add(&one_by_one), "{text:?}");
    }
}
