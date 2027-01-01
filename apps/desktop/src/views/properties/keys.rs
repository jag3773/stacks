use super::*;
use crate::views::{editor, palette};

impl PropertyCard {
    pub(super) fn listen<E: InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        element
            .key_context(crate::ui::keys::context::PROPERTIES)
            .on_action(cx.listener(|this, _: &RowUp, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &RowDown, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &CellLeft, _, cx| this.side(Part::Name, cx)))
            .on_action(cx.listener(|this, _: &CellRight, _, cx| this.side(Part::Value, cx)))
            .on_action(cx.listener(|this, _: &CellNext, window, cx| this.tab(true, window, cx)))
            .on_action(cx.listener(|this, _: &CellPrevious, window, cx| this.tab(false, window, cx)))
            .on_action(cx.listener(|this, _: &Edit, window, cx| {
                if this.typing.is_none() {
                    this.edit(window, cx);
                }
            }))
            .on_key_down(cx.listener(|this, e: &gpui::KeyDownEvent, window, cx| {
                if this.typing.is_some() || e.keystroke.modifiers.modified() {
                    return;
                }
                match e.keystroke.key.as_str() {
                    "space" => this.edit(window, cx),
                    "backspace" => this.remove(this.at.0, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_action(cx.listener(|this, _: &OpenLink, _, cx| {
                if let Some(link) = this.link_here() {
                    cx.emit(CardEvent::Open(link, false));
                }
            }))
            .on_action(cx.listener(|this, _: &Remove, _, cx| {
                if this.typing.is_none() {
                    this.remove(this.at.0, cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Leave, _, cx| cx.emit(CardEvent::Leave(Exit::Back))))
            .on_action(cx.listener(|this, _: &editor::Undo, _, cx| this.turn(CardEvent::Undo, cx)))
            .on_action(cx.listener(|this, _: &editor::Redo, _, cx| this.turn(CardEvent::Redo, cx)))
            .on_action(cx.listener(|this, _: &palette::Prev, _, cx| this.choose(false, cx)))
            .on_action(cx.listener(|this, _: &palette::Next, _, cx| this.choose(true, cx)))
    }

    fn turn(&mut self, event: CardEvent, cx: &mut Context<Self>) {
        if self.typing.is_none() {
            cx.emit(event);
        }
    }

    fn step(&mut self, down: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.typing.is_some() {
            return;
        }
        match (down, self.at.0) {
            (false, 0) => return cx.emit(CardEvent::Leave(Exit::Above)),
            (true, row) if row + 1 >= self.rows.len() => return cx.emit(CardEvent::Leave(Exit::Below)),
            (false, row) => self.at.0 = row - 1,
            (true, row) => self.at.0 = row + 1,
        }
        self.take_keys(window, cx);
    }

    fn side(&mut self, part: Part, cx: &mut Context<Self>) {
        if self.typing.is_none() {
            self.at.1 = part;
            cx.notify();
        }
    }

    fn tab(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on && self.draft.is_some() && self.typing.as_ref().is_some_and(|t| t.part == Part::Name) {
            return self.done(window, cx);
        }
        self.commit(cx);
        let (row, part) = self.at;
        self.at = match (on, part) {
            (true, Part::Name) => (row, Part::Value),
            (false, Part::Value) => (row, Part::Name),
            (true, Part::Value) if row + 1 >= self.rows.len() => return cx.emit(CardEvent::Leave(Exit::Below)),
            (true, Part::Value) => (row + 1, Part::Name),
            (false, Part::Name) if row == 0 => return cx.emit(CardEvent::Leave(Exit::Above)),
            (false, Part::Name) => (row - 1, Part::Value),
        };
        self.take_keys(window, cx);
    }

    fn choose(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.offered(cx).len();
        self.pick = match (self.pick, down) {
            _ if count == 0 => None,
            (None, true) => Some(0),
            (None, false) => Some(count - 1),
            (Some(at), true) => Some(at + 1).filter(|at| *at < count),
            (Some(at), false) => at.checked_sub(1),
        };
        cx.notify();
    }
}
