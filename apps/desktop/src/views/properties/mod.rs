//! The properties of a note as a card: its path, then a row per property, a name and a value. The card knows
//! nothing of the note's text: it shows what `show` gives it and says what to change (`CardEvent`); the editor
//! writes it.

mod keys;
mod render;
mod typing;
mod value;

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Pixels, SharedString, Subscription, Window,
    prelude::*,
};
use logic::{
    front::{Property, PropertyValue, join_items, retyped},
    lang::tr,
    markdown::Link,
};

use crate::{
    ui::theme::Theme,
    views::field::{Field, FieldEvent},
};

pub use typing::line_of;
pub use value::pieces;

gpui::actions!(
    properties,
    [
        RowUp,
        RowDown,
        CellLeft,
        CellRight,
        CellNext,
        CellPrevious,
        /// Rewrites the cell, or checks the box.
        Edit,
        /// Follows the link of the cell.
        OpenLink,
        Remove,
        Leave
    ]
);

pub type Rows = Rc<Vec<Property>>;

/// What the card asks of the note.
pub enum CardEvent {
    Set(String, PropertyValue),
    Remove(String),
    Rename(String, String),
    /// Back to the text: above the card, below it, or where the caret was.
    Leave(Exit),
    /// With Shift: in the other pane.
    Open(Link, bool),
    /// The YAML, the caret on this property.
    Source(Option<String>),
    Undo,
    Redo,
    /// The keys moved in the card: the cell that has them must be in sight.
    Moved,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Exit {
    Above,
    Below,
    Back,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Name,
    Value,
}

/// What is typed in a cell. The row of a property being added is the one after the last.
struct Typing {
    row: usize,
    part: Part,
    field: Entity<Field>,
    _heard: [Subscription; 2],
}

pub struct PropertyCard {
    focus: FocusHandle,
    theme: Theme,
    /// Where the note is, from the vault.
    path: SharedString,
    rows: Rows,
    /// Why the YAML cannot be shown as a card; the card is then this one line.
    problem: Option<SharedString>,
    /// The names of the properties of the vault, the most used first.
    names: Rc<Vec<String>>,
    /// The cell that has the keys.
    at: (usize, Part),
    typing: Option<Typing>,
    /// The property being added, once it has a name.
    draft: Option<String>,
    /// The app began it, not the user: left without a value, it is not written.
    asked: bool,
    /// The name chosen in the list under the field.
    pick: Option<usize>,
    /// Where the cell that has the keys was last drawn.
    seen: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EventEmitter<CardEvent> for PropertyCard {}

impl Focusable for PropertyCard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PropertyCard {
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            theme,
            path: SharedString::default(),
            rows: Rows::default(),
            problem: None,
            names: Rc::default(),
            at: (0, Part::Value),
            typing: None,
            draft: None,
            asked: false,
            pick: None,
            seen: Rc::default(),
        }
    }

    /// What the card shows from now on. A row that went takes what was typed in it along.
    pub fn show(&mut self, rows: Rows, problem: Option<SharedString>, cx: &mut Context<Self>) {
        if Rc::ptr_eq(&self.rows, &rows) && self.problem == problem {
            return;
        }
        let moved = self.typing.as_ref().is_some_and(|typing| {
            self.draft.is_none()
                && self.rows.get(typing.row).map(|row| &row.name) != rows.get(typing.row).map(|row| &row.name)
        });
        if moved || problem.is_some() {
            (self.typing, self.draft) = (None, None);
        }
        (self.rows, self.problem) = (rows, problem);
        self.at.0 = self.at.0.min(self.rows.len().saturating_sub(1));
        cx.notify();
    }

    /// Where the note is, the names other notes use, the theme.
    pub fn set_place(&mut self, path: SharedString, names: Rc<Vec<String>>, theme: Theme, cx: &mut Context<Self>) {
        if self.path == path && Rc::ptr_eq(&self.names, &names) && self.theme == theme {
            return;
        }
        if self.theme != theme
            && let Some(typing) = &self.typing
        {
            typing.field.update(cx, |field, cx| field.set_theme(theme, cx));
        }
        (self.path, self.names, self.theme) = (path, names, theme);
        cx.notify();
    }

    /// What was being typed is dropped: the card is another note's.
    pub fn forget(&mut self, cx: &mut Context<Self>) {
        (self.typing, self.draft, self.at) = (None, None, (0, Part::Value));
        cx.notify();
    }

    /// A property is being added: the card stays, even for a note that has none.
    pub fn adding(&self) -> bool {
        self.draft.is_some()
    }

    /// The field of a cell is open.
    pub fn is_typed_in(&self) -> bool {
        self.typing.is_some()
    }

    /// The card has the keys, or the field of one of its cells does.
    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    /// Where the cell that has the keys is, in the window.
    pub fn cell_seen(&self) -> Option<Bounds<Pixels>> {
        self.seen.get()
    }

    /// The keys come from the text: to the first row, or to the last one.
    pub fn enter(&mut self, first: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.at = (if first { 0 } else { self.rows.len().saturating_sub(1) }, Part::Value);
        self.take_keys(window, cx);
    }

    fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.emit(CardEvent::Moved);
        cx.notify();
    }

    /// A new row, its name to type.
    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        (self.draft, self.asked) = (Some(String::new()), false);
        self.type_in(self.rows.len(), Part::Name, "", window, cx);
    }

    /// The value of the property `name` to type, for someone who was told that it lacks: nothing typed, nothing changes.
    pub fn ask(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        if let Some(row) = self.rows.iter().position(|row| row.name == name) {
            self.at = (row, Part::Value);
            return self.edit(window, cx);
        }
        (self.draft, self.asked) = (Some(name.to_string()), true);
        self.type_in(self.rows.len(), Part::Value, "", window, cx);
    }

    /// The first link of the cell that has the keys.
    fn link_here(&self) -> Option<Link> {
        self.rows
            .get(self.at.0)?
            .value
            .items()
            .iter()
            .find_map(|item| pieces(item).into_iter().find_map(|(_, link)| link))
    }

    /// What is typed in the card, for a test.
    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> Option<String> {
        self.typing.as_ref().map(|typing| typing.field.read(cx).text().to_string())
    }

    /// The rows, the cell that has the keys and the names offered, for a test.
    #[cfg(test)]
    pub fn shown(&self, cx: &App) -> (Rows, (usize, Part), Vec<String>) {
        (self.rows.clone(), self.at, self.offered(cx))
    }
}

/// The name of a cell to add, in the words of the interface.
fn add_label() -> &'static str {
    tr("Add property", "Ajouter une propriété")
}
