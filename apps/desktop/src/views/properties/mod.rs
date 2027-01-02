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
    [RowUp, RowDown, CellLeft, CellRight, CellNext, CellPrevious, Edit, OpenLink, Remove, Leave]
);

pub type Rows = Rc<Vec<Property>>;

pub enum CardEvent {
    Set(String, PropertyValue),
    Remove(String),
    Rename(String, String),
    Leave(Exit),
    Open(Link, bool),
    Source(Option<String>),
    Undo,
    Redo,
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

struct Typing {
    row: usize,
    part: Part,
    field: Entity<Field>,
    _heard: [Subscription; 2],
}

pub struct PropertyCard {
    focus: FocusHandle,
    theme: Theme,
    path: SharedString,
    rows: Rows,
    problem: Option<SharedString>,
    names: Rc<Vec<String>>,
    at: (usize, Part),
    typing: Option<Typing>,
    draft: Option<String>,
    asked: bool,
    pick: Option<usize>,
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

    pub fn forget(&mut self, cx: &mut Context<Self>) {
        (self.typing, self.draft, self.at) = (None, None, (0, Part::Value));
        cx.notify();
    }

    pub fn adding(&self) -> bool {
        self.draft.is_some()
    }

    pub fn is_typed_in(&self) -> bool {
        self.typing.is_some()
    }

    pub fn has_keys(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
    }

    pub fn cell_seen(&self) -> Option<Bounds<Pixels>> {
        self.seen.get()
    }

    pub fn enter(&mut self, first: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.at = (if first { 0 } else { self.rows.len().saturating_sub(1) }, Part::Value);
        self.take_keys(window, cx);
    }

    fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.emit(CardEvent::Moved);
        cx.notify();
    }

    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        (self.draft, self.asked) = (Some(String::new()), false);
        self.type_in(self.rows.len(), Part::Name, "", window, cx);
    }

    pub fn ask(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        if let Some(row) = self.rows.iter().position(|row| row.name == name) {
            return self.edit_named(row, window, cx);
        }
        (self.draft, self.asked) = (Some(name.to_string()), true);
        self.type_in(self.rows.len(), Part::Value, "", window, cx);
    }

    fn link_here(&self) -> Option<Link> {
        self.rows
            .get(self.at.0)?
            .value
            .items()
            .iter()
            .find_map(|item| pieces(item).into_iter().find_map(|(_, link)| link))
    }

    #[cfg(test)]
    pub fn typed(&self, cx: &App) -> Option<String> {
        self.typing.as_ref().map(|typing| typing.field.read(cx).text().to_string())
    }

    #[cfg(test)]
    pub fn shown(&self, cx: &App) -> (Rows, (usize, Part), Vec<String>) {
        (self.rows.clone(), self.at, self.offered(cx))
    }
}

fn add_label() -> &'static str {
    tr("Add property", "Ajouter une propriété")
}
