//! Typing in a cell: the field over it, and what it changes.

use super::*;
use crate::views::properties::line_of;
use logic::front::retyped;

pub(super) struct Typing {
    pub(super) note: VaultPath,
    pub(super) property: String,
    old: PropertyValue,
    pub(super) field: Entity<Field>,
    _heard: [Subscription; 2],
}

impl ListView {
    /// The cell that has the keys is typed in; a box is checked, and so is an empty cell among boxes.
    pub(super) fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit(cx);
        let (line, column) = self.at;
        let Some(row) = self.row_at(line) else { return };
        let Some(property) = self.shown.rows.columns.get(column).and_then(|column| column.property()) else { return };
        let (note, property, old) = (row.path.clone(), property.to_string(), self.value(row, column).clone());
        let boxes = self.shown.columns.get(column).is_some_and(|look| look.boxes);
        match &old {
            value if matches!(value, PropertyValue::Bool(_)) || (boxes && value.is_empty()) => {
                let value = PropertyValue::Bool(*value != PropertyValue::Bool(true));
                self.wrote(&note, &property, value.clone());
                cx.emit(ListEvent::Edit(CellEdit { note, property, was: old, change: Change::Set(value) }));
                return cx.notify();
            }
            value if value.text().contains('\n') => return cx.emit(ListEvent::Unwritable),
            _ => {}
        }
        let theme = self.theme;
        let field = cx.new(|cx| {
            let mut field = Field::new(&line_of(&old), theme, cx).scrolling();
            field.select_all(cx);
            field
        });
        let handle = field.focus_handle(cx);
        window.focus(&handle, cx);
        let heard = [
            cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
                FieldEvent::Done => {
                    this.commit(cx);
                    window.focus(&this.focus, cx);
                }
                FieldEvent::Cancel => {
                    this.typing = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
                FieldEvent::Changed => {}
            }),
            // A click elsewhere keeps what was typed.
            cx.on_blur(&handle, window, |this, window, cx| {
                if window.is_window_active() {
                    this.commit(cx);
                }
            }),
        ];
        self.typing = Some(Typing { note, property, old, field, _heard: heard });
        self.show_cursor(cx);
    }

    pub(super) fn commit(&mut self, cx: &mut Context<Self>) {
        if let Some(edit) = self.typed(cx) {
            cx.emit(ListEvent::Edit(edit));
        }
    }

    /// The typing ends: what it changes, if it says something else.
    pub fn typed(&mut self, cx: &mut Context<Self>) -> Option<CellEdit> {
        let Typing { note, property, old, field, .. } = self.typing.take()?;
        cx.notify();
        let text = field.read(cx).text().trim().to_string();
        if text == line_of(&old) {
            return None;
        }
        self.wrote(&note, &property, retyped(&property, Some(&old), &text));
        Some(CellEdit { note, property, was: old, change: Change::Typed(text) })
    }

    /// The cell shows its new value without waiting for the index.
    fn wrote(&mut self, note: &VaultPath, property: &str, value: PropertyValue) {
        self.written.insert((note.clone(), property.to_string()), (value, self.state));
    }

    /// The note could not be written: its cells show what it holds.
    pub fn refused(&mut self, note: &VaultPath, cx: &mut Context<Self>) {
        self.written.retain(|(of, _), _| of != note);
        cx.notify();
    }
}
