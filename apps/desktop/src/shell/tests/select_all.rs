//! Select All and the properties the card hides: what is not seen is not erased.

use super::properties::{NOTE, open};
use super::*;
use crate::views::editor::Shown as Front;

/// The front matter of the note, and what follows it.
fn halves() -> (&'static str, &'static str) {
    NOTE.split_at(NOTE.find("# Titre").unwrap())
}

#[gpui::test]
fn select_all_leaves_the_hidden_properties(cx: &mut TestAppContext) {
    let (yaml, body) = halves();
    let mut w = open(cx, "select-all", NOTE);
    assert_eq!(w.front(), Front::Card);
    w.keys("secondary-a");
    w.typed("neuf");
    assert_eq!(w.text(), format!("{yaml}neuf"), "typing replaces the text, not the properties");
    assert_eq!(w.saved(), format!("{yaml}neuf"));
    w.keys("secondary-z");
    assert_eq!(w.text(), NOTE);
    for key in ["backspace", "delete", "secondary-x"] {
        w.keys("secondary-a");
        w.keys(key);
        assert_eq!((w.text().as_str(), w.front()), (yaml, Front::Card), "{key}");
        w.keys("secondary-z");
        assert_eq!(w.text(), NOTE, "{key}");
    }
    assert_eq!(w.cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some(body), "cut: what was seen");
}

#[gpui::test]
fn select_all_takes_the_properties_that_show_as_text(cx: &mut TestAppContext) {
    let mut w = open(cx, "select-all-yaml", NOTE);
    w.keys("secondary-home secondary-home");
    assert_eq!(w.front(), Front::Text);
    w.keys("secondary-a");
    assert_eq!(w.front(), Front::Text, "what is selected shows");
    w.typed("tout");
    assert_eq!(w.text(), "tout");
    w.keys("secondary-z secondary-home secondary-home secondary-shift-end");
    assert_eq!((w.caret(), w.front()), (NOTE.len(), Front::Text), "a selection that starts in the lines shows them");
}
