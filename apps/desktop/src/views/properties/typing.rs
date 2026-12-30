//! Typing in a cell: the field over it, what is kept of it, and the names offered for a new property.

use super::*;

/// Names offered at once under the field.
const OFFERED: usize = 8;

/// The value as the line that is typed over.
pub fn line_of(value: &PropertyValue) -> String {
    match value {
        PropertyValue::List(items) => join_items(items),
        other => other.text(),
    }
}

impl PropertyCard {
    /// The names other notes use that hold what is typed and that this note does not have yet.
    pub(super) fn offered(&self, cx: &App) -> Vec<String> {
        let Some(typing) = self.typing.as_ref().filter(|t| self.draft.is_some() && t.part == Part::Name) else {
            return Vec::new();
        };
        let typed = typing.field.read(cx).text().trim().to_lowercase();
        let new = |name: &&String| !self.rows.iter().any(|row| row.name == **name);
        let starts = |name: &String| name.to_lowercase().starts_with(&typed);
        let holds = |name: &String| !starts(name) && name.to_lowercase().contains(&typed);
        let first = self.names.iter().filter(new).filter(|name| starts(name));
        first.chain(self.names.iter().filter(new).filter(|name| holds(name))).take(OFFERED).cloned().collect()
    }

    pub(super) fn type_in(&mut self, row: usize, part: Part, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let field = cx.new(|cx| {
            let mut field = Field::new(text, theme, cx).scrolling();
            field.select_all(cx);
            field
        });
        let handle = field.focus_handle(cx);
        window.focus(&handle, cx);
        let heard = [
            cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
                FieldEvent::Done => this.done(window, cx),
                FieldEvent::Cancel => this.give_up(window, cx),
                FieldEvent::Changed => {
                    this.pick = None;
                    cx.notify();
                }
            }),
            // A click elsewhere keeps what was typed.
            cx.on_blur(&handle, window, |this, window, cx| {
                if window.is_window_active() {
                    this.commit(cx);
                }
            }),
        ];
        (self.at, self.pick) = ((row, part), None);
        self.typing = Some(Typing { row, part, field, _heard: heard });
        cx.emit(CardEvent::Moved);
        cx.notify();
    }

    /// Enter in a field: what is typed is kept. The name of a new property leads to its value.
    pub(super) fn done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let naming = self.draft.is_some() && self.typing.as_ref().is_some_and(|t| t.part == Part::Name);
        if !naming {
            self.commit(cx);
            return self.take_keys(window, cx);
        }
        let offered = self.pick.and_then(|pick| self.offered(cx).into_iter().nth(pick));
        let typed = self.typing.as_ref().map(|t| t.field.read(cx).text().trim().to_string()).unwrap_or_default();
        let name = offered.unwrap_or(typed);
        if name.is_empty() {
            return self.give_up(window, cx);
        }
        self.typing = None;
        // The note has it already: its value is what there is to type.
        if let Some(row) = self.rows.iter().position(|row| row.name == name) {
            self.draft = None;
            return self.edit_named(row, window, cx);
        }
        self.draft = Some(name);
        self.type_in(self.rows.len(), Part::Value, "", window, cx);
    }

    /// Escape in a field: nothing changes.
    fn give_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.typing, self.draft) = (None, None);
        self.at.0 = self.at.0.min(self.rows.len().saturating_sub(1));
        match self.rows.is_empty() {
            true => cx.emit(CardEvent::Leave(Exit::Back)),
            false => self.take_keys(window, cx),
        }
        cx.notify();
    }

    /// Writes what is typed.
    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        if let Some(change) = self.typed_change(cx) {
            cx.emit(change);
        }
    }

    /// The typing ends: what it changes, if it says something else. A name given to no value yet changes nothing.
    pub fn typed_change(&mut self, cx: &mut Context<Self>) -> Option<CardEvent> {
        let typing = self.typing.take()?;
        cx.notify();
        let text = typing.field.read(cx).text().trim().to_string();
        let draft = self.draft.take();
        match (draft, typing.part, self.rows.get(typing.row)) {
            (Some(_), Part::Value, _) if self.asked && text.is_empty() => None,
            (Some(name), Part::Value, _) => {
                let value = retyped(&name, None, &text);
                Some(CardEvent::Set(name, value))
            }
            (None, Part::Name, Some(Property { name, .. })) if !text.is_empty() && text != *name => {
                Some(CardEvent::Rename(name.clone(), text))
            }
            (None, Part::Value, Some(Property { name, value: old, .. })) if text != line_of(old) => {
                Some(CardEvent::Set(name.clone(), retyped(name, Some(old), &text)))
            }
            _ => None,
        }
    }

    /// The cell that has the keys is typed in; a box is checked; a value that no line holds is shown as YAML.
    pub(super) fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (row, part) = self.at;
        let Some(Property { name, value, one_line }) = self.rows.get(row).cloned() else { return self.add(window, cx) };
        match (part, value) {
            (Part::Name, _) => self.type_in(row, part, &name, window, cx),
            (_, PropertyValue::Bool(on)) => {
                cx.emit(CardEvent::Set(name, PropertyValue::Bool(!on)));
                self.take_keys(window, cx);
            }
            _ if !one_line => cx.emit(CardEvent::Source(Some(name))),
            (_, value) => self.type_in(row, part, &line_of(&value), window, cx),
        }
    }

    /// The value of a row found by its name is typed in. A box only takes the keys: to edit it is to check it.
    pub(super) fn edit_named(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.at = (row, Part::Value);
        match self.rows[row].value {
            PropertyValue::Bool(_) => self.take_keys(window, cx),
            _ => self.edit(window, cx),
        }
    }

    pub(super) fn remove(&mut self, row: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(row) {
            cx.emit(CardEvent::Remove(row.name.clone()));
        }
    }
}
