//! A question with one answer to give: what will be done, and the button that does it.

use gpui::{Context, EventEmitter, FocusHandle, Focusable, SharedString, Window, div, prelude::*};
use logic::lang::tr;

use super::dialog::{DialogEvent, Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

pub struct Ask {
    focus: FocusHandle,
    title: SharedString,
    lines: Vec<SharedString>,
    /// What the main button says: what it does.
    answer: SharedString,
    /// Enter does not give the answer, only its button does: the key may be left over from what asked.
    pub risky: bool,
    pub step: Step,
    theme: Theme,
}

impl EventEmitter<DialogEvent> for Ask {}

impl Focusable for Ask {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Ask {
    pub fn new(title: &str, lines: &[&str], answer: &str, theme: Theme, cx: &mut Context<Self>) -> Ask {
        Ask {
            focus: cx.focus_handle(),
            title: title.to_string().into(),
            lines: lines.iter().map(|line| line.to_string().into()).collect(),
            answer: answer.to_string().into(),
            risky: false,
            step: Step::Ready,
            theme,
        }
    }

    /// What it asks, for a test.
    #[cfg(test)]
    pub fn title(&self) -> &str {
        &self.title
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.step, Step::Running(_)) {
            cx.emit(DialogEvent::Confirm);
        }
    }
}

impl Render for Ask {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let busy = matches!(self.step, Step::Running(_));
        let body = div().flex().flex_col().gap(t.px(8.)).children(self.lines.iter().cloned());
        let buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), self.risky, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DialogEvent::Cancel)))
                .into_any_element(),
            button("dialog-confirm", self.answer.clone(), !self.risky, busy, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        frame("ask", self.title.clone(), body, &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| {
                if !this.risky {
                    this.confirm(cx);
                }
            }))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DialogEvent::Cancel)))
    }
}
