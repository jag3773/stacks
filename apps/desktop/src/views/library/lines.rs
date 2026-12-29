//! A field of several lines, one entry to a line: the authors of a source, the values of a setting. Enter goes to a
//! new line, Backspace in an empty one takes it away, a text of several lines pasted fills as many.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Subscription, Window, div, prelude::*};

use super::{dialog::label, follow::Follow};
use crate::{
    ui::{
        line::{Backspace, Paste},
        theme::Theme,
        widgets::field_frame,
    },
    views::{
        field::{Field, FieldEvent},
        palette::{Next, Prev},
    },
};

pub enum LinesEvent {
    Changed,
    /// Escape in one of the lines.
    Cancel,
}

pub struct Lines {
    /// One at least.
    rows: Vec<(Entity<Field>, Subscription)>,
    name: &'static str,
    hint: &'static str,
    theme: Theme,
}

impl EventEmitter<LinesEvent> for Lines {}

impl Focusable for Lines {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.rows[0].0.focus_handle(cx)
    }
}

impl Lines {
    /// `name` is over it when it is not empty; `hint` in its first line while that one is.
    pub fn new(
        text: &str,
        name: &'static str,
        hint: &'static str,
        theme: Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Lines {
        let mut lines = Lines { rows: Vec::new(), name, hint, theme };
        for (at, line) in text.split('\n').enumerate() {
            lines.add(at, line, window, cx);
        }
        lines
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.rows.iter().for_each(|(field, _)| field.update(cx, |field, cx| field.set_theme(theme, cx)));
        cx.notify();
    }

    /// What is typed, without the empty lines.
    pub fn text(&self, cx: &gpui::App) -> String {
        let lines: Vec<&str> = self.rows.iter().map(|(field, _)| field.read(cx).text().trim()).collect();
        lines.into_iter().filter(|line| !line.is_empty()).collect::<Vec<_>>().join("\n")
    }

    fn add(&mut self, at: usize, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let field = cx.new(|cx| Field::new(text, theme, cx).scrolling().in_form());
        let heard = cx.subscribe_in(&field, window, |this, field, event, window, cx| match event {
            FieldEvent::Changed => cx.emit(LinesEvent::Changed),
            FieldEvent::Cancel => cx.emit(LinesEvent::Cancel),
            FieldEvent::Done => {
                let at = this.rows.iter().position(|(row, _)| row == field).map_or(this.rows.len(), |at| at + 1);
                this.add(at, "", window, cx);
                this.go_to(at, window, cx);
            }
        });
        self.rows.insert(at.min(self.rows.len()), (field, heard));
        cx.notify();
    }

    fn go_to(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((field, _)) = self.rows.get(at) {
            window.focus(&field.focus_handle(cx), cx);
        }
    }

    fn at(&self, window: &Window, cx: &gpui::App) -> Option<usize> {
        self.rows.iter().position(|(field, _)| field.focus_handle(cx).is_focused(window))
    }

    /// Backspace in an empty line. False: the line handles the key.
    fn take_away(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.at(window, cx).filter(|at| self.rows[*at].0.read(cx).text().is_empty()) else {
            return false;
        };
        if self.rows.len() > 1 {
            self.go_to(if at == 0 { 1 } else { at - 1 }, window, cx);
            drop(self.rows.remove(at));
            cx.emit(LinesEvent::Changed);
            cx.notify();
        }
        true
    }

    /// A pasted text of several lines. False: the line handles the key.
    fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let text = cx.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        let (Some(at), true) = (self.at(window, cx), lines.len() > 1) else { return false };
        self.rows[at].0.update(cx, |field, cx| field.insert(lines[0], cx));
        for (n, line) in lines.iter().enumerate().skip(1) {
            self.add(at + n, line, window, cx);
        }
        self.go_to(at + lines.len() - 1, window, cx);
        true
    }
}

impl Render for Lines {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let alone = self.rows.len() == 1;
        let rows = self.rows.iter().enumerate().map(|(at, (field, _))| {
            let (on, empty) = (field.focus_handle(cx).is_focused(window), field.read(cx).text().is_empty());
            let hint = if alone { self.hint } else { "" };
            div()
                .debug_selector(move || format!("line-{at}"))
                .child(field_frame("line", field.clone(), on, empty, hint, t).w_full().h(t.px(34.)).followed())
        });
        // Taken before the line has them, and left to it when they are its own.
        let handled = |did: bool, cx: &mut Context<Self>| {
            if did {
                cx.stop_propagation();
            } else {
                cx.propagate();
            }
        };
        div()
            .capture_action(cx.listener(move |this, _: &Backspace, window, cx| {
                let did = this.take_away(window, cx);
                handled(did, cx);
            }))
            .capture_action(cx.listener(move |this, _: &Paste, window, cx| {
                let did = this.paste(window, cx);
                handled(did, cx);
            }))
            .on_action(cx.listener(|this, _: &Prev, window, cx| {
                let at = this.at(window, cx).unwrap_or(0).saturating_sub(1);
                this.go_to(at, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Next, window, cx| {
                let at = this.at(window, cx).unwrap_or(0) + 1;
                this.go_to(at, window, cx);
            }))
            .w_full()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .when(!self.name.is_empty(), |d| d.child(label(self.name, t)))
            .children(rows)
    }
}
