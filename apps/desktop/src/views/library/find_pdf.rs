//! « Find PDF »: the places an open copy may be taken from. Nothing is downloaded before one is chosen.

use ::library::{
    fulltext::PdfOffer,
    metadata::fulltext::{PdfCandidate, describe_candidate},
};
use gpui::{Context, EventEmitter, FocusHandle, Focusable, Task, Window, div, prelude::*};
use logic::lang::tr;

use super::dialog::{Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss, Next, Prev},
};

pub enum FindPdfEvent {
    Save(PdfCandidate),
    Cancel,
}

pub struct FindPdf {
    focus: FocusHandle,
    /// The name of the source's note.
    note: String,
    pub offer: Option<PdfOffer>,
    at: usize,
    pub step: Step,
    /// The search: dropped with the dialog.
    pub asking: Option<Task<()>>,
    theme: Theme,
}

impl EventEmitter<FindPdfEvent> for FindPdf {}

impl Focusable for FindPdf {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl FindPdf {
    pub fn new(note: &str, theme: Theme, cx: &mut Context<Self>) -> FindPdf {
        let step = Step::Loading(tr("Looking for an open copy", "Recherche d'une copie en libre accès").into());
        FindPdf { focus: cx.focus_handle(), note: note.into(), offer: None, at: 0, step, asking: None, theme }
    }

    fn candidates(&self) -> &[PdfCandidate] {
        self.offer.as_ref().map_or(&[], |offer| &offer.search.candidates)
    }

    fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        if !self.writing() {
            self.at = self.at.saturating_add_signed(by).min(self.candidates().len().saturating_sub(1));
            cx.notify();
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.writing() {
            return;
        }
        if let Some(candidate) = self.candidates().get(self.at).cloned() {
            cx.emit(FindPdfEvent::Save(candidate));
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let rows = self.candidates().iter().enumerate().map(|(at, candidate)| {
            let on = at == self.at;
            div()
                .id(("pdf-copy", at))
                .debug_selector(move || format!("pdf-copy-{at}"))
                .px(t.px(10.))
                .py(t.px(8.))
                .flex()
                .flex_col()
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(describe_candidate(candidate))
                .child(div().text_size(t.font_small()).text_color(t.soft).truncate().child(candidate.url.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.writing() {
                        this.at = at;
                        cx.notify();
                    }
                }))
        });
        let notes = self.offer.iter().flat_map(|offer| &offer.search.notes);
        let notes = notes.map(|note| div().text_size(t.font_small()).text_color(t.soft).child(note.clone()));
        div()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .child(div().text_color(t.soft).child(self.note.clone()))
            .children(rows)
            .children(notes)
    }
}

impl Render for FindPdf {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let off = self.writing() || self.candidates().is_empty();
        let buttons = vec![
            button("dialog-cancel", tr("Close", "Fermer"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(FindPdfEvent::Cancel)))
                .into_any_element(),
            button("dialog-confirm", tr("Download and attach", "Télécharger et joindre"), true, off, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        let title = tr("Find a PDF", "Trouver un PDF");
        frame("find-pdf", title, self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(FindPdfEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}
