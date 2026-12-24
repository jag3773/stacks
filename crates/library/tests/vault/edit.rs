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
