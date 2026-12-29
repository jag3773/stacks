//! The keys of the table, and those of the filter above it.

use super::*;
use gpui::KeyDownEvent;

impl ListView {
    /// The handlers of the table's keys, on its element. A cell being typed in keeps its own.
    pub(super) fn listen<E: InteractiveElement>(element: E, cx: &mut Context<Self>) -> E {
        macro_rules! on {
            ($element:expr, $($action:ty => $act:expr),+ $(,)?) => {
                $element$(.on_action(cx.listener(|this: &mut Self, _: &$action, window: &mut Window, cx| {
                    if this.typing.is_none() {
                        let act: fn(&mut Self, &mut Window, &mut Context<Self>) = $act;
                        act(this, window, cx);
                    }
                })))+
            };
        }
        on!(element.key_context(crate::ui::keys::context::BASE),
            RowUp => |this, _, cx| this.step(-1, cx),
            RowDown => |this, _, cx| this.step(1, cx),
            PageUp => |this, _, cx| this.step(-this.page(), cx),
            PageDown => |this, _, cx| this.step(this.page(), cx),
            FirstRow => |this, _, cx| this.step(isize::MIN, cx),
            LastRow => |this, _, cx| this.step(isize::MAX, cx),
            ExtendUp => |this, _, cx| this.extend(this.beyond(-1), cx),
            ExtendDown => |this, _, cx| this.extend(this.beyond(1), cx),
            CellLeft => |this, _, cx| this.side(false, cx),
            CellRight => |this, _, cx| this.side(true, cx),
            OpenRow => |this, _, cx| this.open(false, cx),
            OpenRowAside => |this, _, cx| this.open(true, cx),
            EditCell => |this, window, cx| this.edit(window, cx),
            SelectAll => |this, _, cx| this.select_all(cx),
            FilterRows => |this, window, cx| window.focus(&this.filter.focus_handle(cx), cx),
            SortUp => |this, _, cx| this.sort_by(this.at.1, Some(false), cx),
            SortDown => |this, _, cx| this.sort_by(this.at.1, Some(true), cx),
            NextView => |this, _, cx| this.turn_view(true, cx),
            PreviousView => |this, _, cx| this.turn_view(false, cx),
            CopyLinks => |this, _, cx| cx.emit(ListEvent::Act(COPY_LINKS, this.aimed())),
            Release => |this, _, cx| match this.selected.is_empty() {
                true => this.clear_filter(cx),
                false => this.let_go(cx),
            },
        )
        // Not shortcuts, which would be taken from what is typed: Space selects, a letter filters.
        .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
            let keys = &e.keystroke;
            let held = keys.modifiers.control || keys.modifiers.alt || keys.modifiers.platform;
            if this.typing.is_some() || held || !this.focus.is_focused(window) {
                return;
            }
            match &keys.key_char {
                _ if keys.key == "space" => this.toggle(this.at.0, cx),
                Some(typed) if !typed.chars().any(char::is_control) => {
                    window.focus(&this.filter.focus_handle(cx), cx);
                    this.filter.update(cx, |filter, cx| filter.insert(typed, cx));
                }
                _ => return,
            }
            cx.stop_propagation();
        }))
    }

    /// Enter goes from the filter to the rows it kept, Escape clears it.
    pub(super) fn hear_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.heard.is_some() {
            return;
        }
        self.heard = Some(cx.subscribe_in(&self.filter, window, |this, _, event, window, cx| match event {
            FieldEvent::Changed => this.refilter(cx),
            FieldEvent::Done => window.focus(&this.focus, cx),
            FieldEvent::Cancel => {
                this.clear_filter(cx);
                window.focus(&this.focus, cx);
            }
        }));
    }

    fn side(&mut self, on: bool, cx: &mut Context<Self>) {
        let last = self.shown.rows.columns.len().saturating_sub(1);
        self.at.1 = if on { (self.at.1 + 1).min(last) } else { self.at.1.saturating_sub(1) };
        self.show_cursor(cx);
    }

    fn open(&mut self, aside: bool, cx: &mut Context<Self>) {
        if let Some(row) = self.row_at(self.at.0) {
            let note = row.path.clone();
            cx.emit(ListEvent::Open(note, aside));
        }
    }

    /// The view after or before this one, round to the other end.
    fn turn_view(&mut self, on: bool, cx: &mut Context<Self>) {
        let count = self.base.as_ref().map_or(0, |base| base.views.len());
        if count > 1 {
            self.show_view((self.view + if on { 1 } else { count - 1 }) % count, cx);
        }
    }

    pub(super) fn clear_filter(&mut self, cx: &mut Context<Self>) {
        if !self.filter.read(cx).text().is_empty() {
            self.filter.update(cx, |filter, cx| filter.clear(cx));
            self.refilter(cx);
        }
    }
}

/// The id of the action that copies links to the notes: the key and the bar ask for the same.
pub const COPY_LINKS: &str = "copy-links";
