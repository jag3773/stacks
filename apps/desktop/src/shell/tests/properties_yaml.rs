//! The card of the properties and the YAML it stands for: shown when asked, when it cannot be read, when a line does
//! not hold a value; and the links of the card.

use super::properties::{NOTE, Window, open};
use super::*;
use crate::views::editor::Shown as Front;

#[gpui::test]
fn the_yaml_shows_when_asked_and_when_it_cannot_be_read(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-yaml", NOTE);
    w.click("property-yaml");
    assert_eq!((w.front(), w.caret()), (Front::Text, 4));
    // It stays while one is elsewhere in the note, until the card is asked for again.
    w.keys("secondary-end");
    assert_eq!(w.front(), Front::Text);
    w.shell.update_in(w.cx, |s, window, cx| s.toggle_properties(window, cx));
    w.settle();
    assert_eq!(w.front(), Front::Card);
    // Broken by hand: its text, and what is wrong; never a card.
    w.keys("secondary-home secondary-home down home");
    w.typed("a: [1");
    w.keys("enter");
    assert_eq!(w.front(), Front::Text, "nothing is said while it is being written");
    w.keys("secondary-end");
    assert_eq!(w.front(), Front::Problem);
    let problem = w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).property_card().is_none());
    assert!(problem && w.cx.debug_bounds("properties-problem").is_some());
    let before = w.text();
    w.keys("secondary-;");
    w.typed("");
    assert_eq!((w.front(), w.text()), (Front::Problem, before), "nothing is added to what cannot be read");
}

#[gpui::test]
fn what_a_line_cannot_hold_is_left_to_the_yaml(cx: &mut TestAppContext) {
    let text = "---\ntitre: x\nplan:\n  a: 1\nrésumé: |\n  Une ligne\n  Deux\n---\nTexte\n";
    let mut w = open(cx, "props-nested", text);
    assert_eq!(w.front(), Front::Card);
    for (row, key) in [(1, "plan:"), (2, "résumé:")] {
        w.shell.update_in(w.cx, |s, window, cx| {
            let card = s.pane().editor.read(cx).property_card().unwrap().clone();
            card.update(cx, |card, cx| card.enter(true, window, cx));
        });
        w.settle();
        w.keys(&vec!["down"; row].join(" "));
        w.keys("enter");
        assert_eq!((w.front(), w.caret()), (Front::Text, text.find(key).unwrap()), "{key}");
        w.shell.update_in(w.cx, |s, window, cx| s.toggle_properties(window, cx));
        w.settle();
    }
    assert_eq!(w.text(), text);
}

#[gpui::test]
fn the_links_of_the_card_open(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-links", NOTE);
    w.click("property-item-link-1000-0");
    let shown = |w: &mut Window| w.shell.read_with(w.cx, |s, _| s.pane().path.clone());
    assert_eq!(shown(&mut w), Some(w.root.join("Andy Clark.md")));
    let note = w.note.clone();
    w.shell.update_in(w.cx, |s, window, cx| s.open(&note, window, cx));
    w.settle();
    w.keys("up up up up up secondary-enter");
    assert_eq!(shown(&mut w), Some(w.root.join("Andy Clark.md")), "by the keys");
    assert_eq!(w.saved(), NOTE);
}

/// Leaving the note or closing its window keeps what is being typed in a cell, in that note and no other.
#[gpui::test]
fn what_is_typed_in_a_cell_is_kept_with_its_note(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-leave", NOTE);
    let type_year = |w: &mut Window, year: &str| {
        w.click("property-value-2");
        w.typed(year);
    };
    let read = |w: &Window, name: &str| fs::read_to_string(w.root.join(name)).unwrap();
    let other = read(&w, "Autre.md");
    type_year(&mut w, "1999");
    assert_eq!(w.text(), NOTE, "still being typed");
    // In the same tab, as a click on a link does.
    let path = w.root.join("Autre.md");
    w.shell.update(w.cx, |s, cx| s.open_note(&path, cx));
    w.settle();
    assert_eq!((read(&w, "Fiche.md"), w.text()), (NOTE.replace("1998", "1999"), other.clone()));
    // The keys are in the text of the other note, not in a card that was the first one's.
    w.keys("secondary-end");
    w.typed("fin");
    assert_eq!(w.text(), format!("{other}fin"));
    type_year(&mut w, "2001");
    assert!(w.shell.update_in(w.cx, |s, window, cx| s.may_close_window(window, cx)));
    assert_eq!(read(&w, "Autre.md"), format!("{}fin", other.replace("2000", "2001")));
}
