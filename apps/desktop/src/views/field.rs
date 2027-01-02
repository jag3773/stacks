use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    App, Bounds, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Pixels, Point,
    TextLayout, UTF16Selection, Window, canvas, div, prelude::*,
};
use zeroize::Zeroize;

use crate::{
    ui::line::{self, Line},
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

pub enum FieldEvent {
    Done,
    Cancel,
    Changed,
}

pub struct Field {
    focus: FocusHandle,
    line: Line,
    theme: Theme,
    layout: Option<TextLayout>,
    scrolls: bool,
    scroll: Rc<Cell<Pixels>>,
    secret: bool,
}

impl Drop for Field {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl EventEmitter<FieldEvent> for Field {}

impl Field {
    pub fn new(text: &str, theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            line: Line::new(text),
            theme,
            layout: None,
            scrolls: false,
            scroll: Rc::default(),
            secret: false,
        }
    }

    pub fn secret(theme: Theme, cx: &mut Context<Self>) -> Self {
        let mut field = Self::new("", theme, cx).scrolling();
        (field.line, field.secret) = (Line::secret(), true);
        field
    }

    fn wipe(&mut self) -> bool {
        if self.secret {
            self.line.text.zeroize();
        }
        self.secret
    }

    pub fn scrolling(mut self) -> Self {
        self.scrolls = true;
        self
    }

    pub fn in_form(mut self) -> Self {
        self.focus = self.focus.clone().tab_index(0).tab_stop(true);
        self
    }

    pub fn text(&self) -> &str {
        &self.line.text
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.line = if self.wipe() { Line::secret() } else { Line::default() };
        cx.notify();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.line.select_all();
        cx.notify();
    }

    pub fn set(&mut self, text: &str, cx: &mut Context<Self>) {
        self.line = Line::new(text);
        self.line.select_all();
        cx.notify();
    }

    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        self.line.insert(text);
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    #[cfg(test)]
    pub fn theme(&self) -> Theme {
        self.theme
    }

    #[cfg(test)]
    pub fn scrolled(&self) -> Pixels {
        self.scroll.get()
    }

    #[cfg(test)]
    pub fn caret(&self) -> Option<Point<Pixels>> {
        self.layout.as_ref()?.position_for_index(self.line.drawn(self.line.cursor()))
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(FieldEvent::Changed);
        cx.notify();
    }
}

impl Focusable for Field {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EntityInputHandler for Field {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        Some(self.line.text_utf16(range))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(self.line.utf16())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.line.marked_utf16()
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.line.unmark();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.commit(range, text);
        self.changed(cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line.compose(range, text, selected);
        self.changed(cx);
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let at = layout.position_for_index(self.line.text_utf16(0..range.start).len())?;
        Some(Bounds::new(at, gpui::size(self.theme.px(2.), layout.line_height())))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let (Ok(at) | Err(at)) = self.layout.as_ref()?.index_for_position(point);
        Some(self.line.text[..self.line.meant(at)].encode_utf16().count())
    }
}

impl Render for Field {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let (focus, entity) = (self.focus.clone(), cx.entity());
        let input = canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| window.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx),
        )
        .size_0();
        let held = self.focus.is_focused(window);
        let (shown, layout) = self.line.shown(if held { t } else { Theme { accent: gpui::transparent_black(), ..t } });
        self.layout = Some(layout.clone());
        let placed = layout.clone();
        let field = div()
            .key_context(crate::ui::keys::context::PALETTE_LINE)
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Confirm, _, cx| cx.emit(FieldEvent::Done)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(FieldEvent::Cancel)))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, e: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&this.focus, cx);
                    let (Ok(at) | Err(at)) = placed.index_for_position(e.position);
                    this.line.place(this.line.meant(at));
                    cx.notify();
                }),
            );
        let field = line::keys(field, cx, |this| Some(&mut this.line), Self::changed)
            .flex_1()
            .min_w_0()
            .cursor_text()
            .child(input);
        if !self.scrolls {
            return field.child(shown);
        }
        let (at, len) = (self.line.drawn(self.line.cursor()), self.line.drawn(self.text().len()));
        let (scroll, room) = (self.scroll.clone(), t.px(6.));
        let this = cx.entity_id();
        let follow = canvas(
            |_, _, _| (),
            move |frame, _, _, cx| {
                let Some(caret) = layout.position_for_index(at) else { return };
                let left = layout.bounds().left();
                let (x, end) = (caret.x - left, layout.position_for_index(len).map_or(caret.x, |end| end.x) - left);
                let was = scroll.get();
                let most = (end + room - frame.size.width).max(gpui::px(0.));
                let now = if x - was > frame.size.width - room {
                    x - frame.size.width + room
                } else if x < was {
                    x
                } else {
                    was
                };
                let now = now.min(most);
                if (now - was).abs() > gpui::px(0.5) {
                    scroll.set(now);
                    cx.defer(move |cx| cx.notify(this));
                }
            },
        );
        field
            .relative()
            .overflow_hidden()
            .whitespace_nowrap()
            .child(shown.flex_none().ml(-self.scroll.get()))
            .child(follow.absolute().inset_0())
    }
}
