//! The card of the properties at the top of a note, worked with the keys and the pointer as a person does.

use super::*;
use crate::views::{editor::Shown as Front, properties::Part};

pub(super) const NOTE: &str = "---\ntype: article # un commentaire\nauthors:\n  - \"[[Andy Clark]]\"\n  - David Chalmers\nyear: 1998\nlu: false\nurl: https://example.org/é\n---\n# Titre\n\nTexte\n";

pub(super) struct Window<'a> {
    pub root: TempDir,
    pub note: PathBuf,
    pub shell: Entity<Shell>,
    pub cx: &'a mut gpui::VisualTestContext,
    _config: platform::config::Isolated,
}

/// A window on a vault that holds `text`, open, and another note with properties of its own.
pub(super) fn open<'a>(cx: &'a mut TestAppContext, name: &str, text: &str) -> Window<'a> {
    let (root, shell, cx, _config) = start(cx, name);
    let note = root.join("Fiche.md");
    fs::write(&note, text).unwrap();
    fs::write(root.join("Autre.md"), "---\nstatut: lu\nstation: nord\nyear: 2000\n---\n# Autre\n").unwrap();
    fs::write(root.join("Andy Clark.md"), "# Andy Clark\n").unwrap();
    shell.update(cx, |s, cx| s.rescan(cx));
    shell.update_in(cx, |s, window, cx| s.open(&note, window, cx));
    cx.run_until_parked();
    let mut window = Window { root, note, shell, cx, _config };
    window.settle();
    window
}

impl Window<'_> {
    pub fn settle(&mut self) {
        for _ in 0..3 {
            self.cx.update(|window, _| window.refresh());
            self.cx.run_until_parked();
        }
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.settle();
    }

    pub fn typed(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.settle();
    }

    pub fn click(&mut self, name: &'static str) {
        let at = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}")).center();
        self.cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        self.cx.simulate_click(at, gpui::Modifiers::none());
        self.settle();
    }

    pub fn text(&mut self) -> String {
        self.shell.read_with(self.cx, |s, cx| s.pane().editor.read(cx).text().to_string())
    }

    pub fn front(&mut self) -> Front {
        self.shell.read_with(self.cx, |s, cx| s.pane().editor.read(cx).front_shown())
    }

    pub fn caret(&mut self) -> usize {
        self.shell.read_with(self.cx, |s, cx| s.pane().editor.read(cx).position())
    }

    /// The cell that has the keys, by the name of its row; nothing when the text has them.
    pub fn cell(&mut self) -> Option<(String, Part)> {
        self.shell.update_in(self.cx, |s, window, cx| {
            let card = s.pane().editor.read(cx).property_card()?.read(cx);
            let (rows, (row, part), _) = card.shown(cx);
            card.has_keys(window, cx).then(|| (rows.get(row).map_or(String::new(), |row| row.name.clone()), part))
        })
    }

    pub fn offered(&mut self) -> Vec<String> {
        self.shell.read_with(self.cx, |s, cx| {
            s.pane().editor.read(cx).property_card().map(|card| card.read(cx).shown(cx).2).unwrap_or_default()
        })
    }

    pub fn saved(&mut self) -> String {
        self.cx.executor().advance_clock(notes::SAVE_DELAY * 2);
        self.settle();
        fs::read_to_string(&self.note).unwrap()
    }
}

fn at(name: &str, part: Part) -> Option<(String, Part)> {
    Some((name.to_string(), part))
}

#[gpui::test]
fn the_front_matter_is_a_card_under_the_title(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-card", NOTE);
    assert_eq!(w.front(), Front::Card);
    let bounds = |w: &mut Window, name: &'static str| w.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
    let (card, page) = (bounds(&mut w, "properties"), bounds(&mut w, "pane-0"));
    assert!(card.left() > page.left() && card.right() < page.right() && card.top() > page.top() + px(50.), "{card:?}");
    for name in
        ["properties-path", "property-name-0", "property-chip-1-1", "property-value-4", "property-text-link-4-0"]
    {
        let part = bounds(&mut w, name);
        assert!(card.contains(&part.center()), "{name}: {part:?} in {card:?}");
    }
    // A click on the first line under the card puts the caret there, whatever lies hidden above.
    let text = line_at(&mut w, "Texte");
    w.cx.simulate_click(text, gpui::Modifiers::none());
    w.settle();
    assert_eq!((w.caret() >= NOTE.find("Texte").unwrap(), w.front()), (true, Front::Card));
    assert_eq!(w.text(), NOTE, "looking changes nothing");
    assert_eq!(w.saved(), NOTE);
    // At every width and size, the card stays in the column of the text and above it.
    for (width, zoom) in [(420., "secondary-="), (1600., "secondary--"), (700., "secondary-0")] {
        w.cx.simulate_resize(size(px(width), px(700.)));
        w.keys(zoom);
        let (card, page) = (bounds(&mut w, "properties"), bounds(&mut w, "pane-0"));
        assert!(card.left() >= page.left() && card.right() <= page.right(), "{width}: {card:?} in {page:?}");
        assert!(line_at(&mut w, "Texte").y > card.bottom(), "{width}: the text is under the card");
    }
}

/// The middle of the line that starts with `words`, in the window.
fn line_at(w: &mut Window, words: &str) -> gpui::Point<gpui::Pixels> {
    let at = w.text().find(words).unwrap();
    w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).point_of(at)).expect("the line is laid out")
}

#[gpui::test]
fn the_keys_go_from_the_text_to_the_card_and_back(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-keys", NOTE);
    let (title, body) = (NOTE.find("# Titre").unwrap(), NOTE.find("# Titre").unwrap() + "# Titre\n".len());
    w.shell.update(w.cx, |s, cx| s.pane().editor.update(cx, |e, cx| e.place_cursor(body, cx)));
    w.settle();
    w.keys("up");
    assert_eq!(w.cell(), at("url", Part::Value), "from under the card, its last row");
    w.keys("up up");
    assert_eq!(w.cell(), at("year", Part::Value));
    w.keys("left");
    assert_eq!(w.cell(), at("year", Part::Name));
    w.keys("tab");
    assert_eq!(w.cell(), at("year", Part::Value));
    w.keys("tab");
    assert_eq!(w.cell(), at("lu", Part::Name));
    w.keys("shift-tab up up");
    assert_eq!(w.cell(), at("type", Part::Value));
    w.keys("up");
    assert_eq!((w.cell(), w.caret()), (None, title + "# Titre".len()), "above the first row, the title");
    w.keys("down");
    assert_eq!(w.cell(), at("type", Part::Value));
    w.keys("escape");
    assert_eq!((w.cell(), w.caret()), (None, title + "# Titre".len()), "Escape: where the caret was");
    w.keys("down down down down down down");
    assert_eq!((w.cell(), w.caret()), (None, body), "past the last row, the text");
    // The start of the text is the title; pressed again, the YAML, and the caret out of it the card again.
    w.keys("secondary-home");
    assert_eq!((w.caret(), w.front()), (title, Front::Card));
    w.keys("backspace");
    assert_eq!(w.text(), NOTE, "nothing before the title to erase");
    w.keys("secondary-home");
    assert_eq!((w.caret(), w.front()), (0, Front::Text));
    w.keys("secondary-end");
    assert_eq!(w.front(), Front::Card);
    // Typed letters stay out of the note while the card has the keys.
    w.keys("secondary-home down");
    w.typed("xyz");
    w.keys("secondary-b");
    assert_eq!(w.text(), NOTE);
}

#[gpui::test]
fn a_cell_is_rewritten_and_nothing_else_moves(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-edit", NOTE);
    // Past the empty line, then up to the third row from the end.
    w.keys("up");
    let caret = w.caret();
    w.keys("up up up enter");
    w.typed("1999");
    w.keys("enter");
    let year = NOTE.replace("1998", "1999");
    assert_eq!(w.text(), year);
    assert_eq!(w.cell(), at("year", Part::Value), "the cell keeps the keys");
    // A box is checked by Enter or Space.
    w.keys("down space");
    assert_eq!(w.text(), year.replace("lu: false", "lu: true"));
    w.keys("enter");
    assert_eq!(w.text(), year);
    // A list is typed with commas; what stays is written as it was.
    w.keys("up up enter");
    assert_eq!(
        w.shell.read_with(w.cx, |s, cx| s.pane().editor.read(cx).property_card().unwrap().read(cx).typed(cx)),
        Some("[[Andy Clark]], David Chalmers".to_string())
    );
    w.keys("end");
    w.typed(", Été 🙂");
    w.keys("enter");
    let list = year.replace("  - David Chalmers\n", "  - David Chalmers\n  - Été 🙂\n");
    assert_eq!(w.text(), list);
    // Escape in a cell leaves it as it was.
    w.keys("up enter");
    w.typed("livre");
    w.keys("escape");
    assert_eq!((w.text(), w.cell()), (list.clone(), at("type", Part::Value)));
    // One step to undo for each; the comment is still there.
    w.keys("secondary-z");
    assert_eq!(w.text(), year);
    w.keys("secondary-z secondary-z secondary-z");
    assert_eq!(w.text(), NOTE);
    w.keys("secondary-shift-z");
    assert_eq!(w.text(), year);
    assert_eq!(w.saved(), year);
    w.keys("escape");
    assert_eq!(w.caret(), caret, "the caret of the text did not move");
}

#[gpui::test]
fn properties_are_added_renamed_and_removed(cx: &mut TestAppContext) {
    let mut w = open(cx, "props-add", NOTE);
    // The names of the other notes are offered, those the note has already are not.
    w.keys("secondary-;");
    assert!(!w.offered().contains(&"year".to_string()), "{:?}", w.offered());
    w.typed("sta");
    assert_eq!(w.offered(), ["station", "statut"]);
    w.keys("down down enter");
    w.typed("à lire");
    w.keys("enter");
    let added = NOTE.replace("/é\n---", "/é\nstatut: à lire\n---");
    assert_eq!(w.text(), added);
    assert_eq!(w.cell(), at("statut", Part::Value));
    // A name of one's own, given up before its value: nothing is written.
    w.keys("secondary-;");
    w.typed("projet");
    w.keys("enter escape");
    assert_eq!(w.text(), added);
    // A name the note has leads to its value.
    w.keys("secondary-;");
    w.typed("type");
    w.keys("enter");
    w.typed("livre");
    w.keys("enter");
    let book = added.replace("type: article", "type: livre");
    assert_eq!(w.text(), book);
    // Renamed; a name taken is refused and said.
    w.keys("left enter");
    w.typed("genre");
    w.keys("enter");
    let named = book.replace("type:", "genre:");
    assert_eq!(w.text(), named);
    w.keys("enter");
    w.typed("year");
    w.keys("enter");
    assert_eq!(w.text(), named);
    assert!(w.shell.read_with(w.cx, |s, _| s.toasts.iter().any(|t| t.text.contains("« year »"))));
    // Removed, by the keys then by the pointer.
    w.keys("delete");
    let less = named.replace("genre: livre # un commentaire\n", "");
    assert_eq!(w.text(), less);
    w.click("property-remove-0");
    assert_eq!(w.text(), less.replace("authors:\n  - \"[[Andy Clark]]\"\n  - David Chalmers\n", ""));
    // The last one takes the block with it, and the text has the keys.
    for _ in 0..4 {
        w.click("property-remove-0");
    }
    assert_eq!((w.text(), w.front(), w.cell()), ("# Titre\n\nTexte\n".to_string(), Front::Text, None));
    w.keys("secondary-end");
    w.typed("fin");
    assert_eq!(w.text(), "# Titre\n\nTexte\nfin");
}

#[gpui::test]
fn a_note_without_properties_gets_its_first_one(cx: &mut TestAppContext) {
    for (n, text) in ["# Titre\n\nTexte\n", "Sans titre\n", "- une\n- deux"].into_iter().enumerate() {
        let mut w = open(cx, &format!("props-first-{n}"), text);
        assert_eq!(w.front(), Front::Text);
        w.keys("secondary-;");
        assert_eq!(w.front(), Front::Card);
        w.keys("escape");
        assert_eq!((w.front(), w.text().as_str(), w.cell()), (Front::Text, text, None), "given up");
        w.keys("secondary-;");
        w.typed("tags");
        w.keys("tab");
        w.typed("a, b");
        w.keys("enter");
        let front = "---\ntags: [a, b]\n---\n";
        let block = "---\ntags:\n  - a\n  - b\n---\n";
        let now = w.text();
        assert!(now == format!("{front}{text}") || now == format!("{block}{text}"), "{now:?}");
        assert_eq!(w.front(), Front::Card);
        w.keys("secondary-z escape");
        assert_eq!((w.front(), w.text().as_str()), (Front::Text, text));
        drop(w);
    }
}
