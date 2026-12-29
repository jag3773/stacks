//! A list of changes, each with a switch: what a lookup would change in a note, or the attachments to repair. Nothing
//! is written before the button.

use gpui::{Context, EventEmitter, FocusHandle, Focusable, SharedString, Task, Window, div, prelude::*};
use logic::lang::{number, tr};

use super::{
    dialog::{Step, button, frame},
    parts::{aside, knob, pick},
};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

/// Changes one dialog holds: past that, it is opened again for the others.
pub const HELD: usize = 200;

/// One change.
pub struct Change {
    pub name: String,
    /// The value it replaces.
    pub was: Option<String>,
    pub now: String,
    pub on: bool,
}

pub enum ChooseEvent {
    /// Those switched on, by their place.
    Apply(Vec<usize>),
    Cancel,
}

pub struct Choose {
    focus: FocusHandle,
    title: SharedString,
    pub about: SharedString,
    changes: Vec<Change>,
    /// How many there are, more than are here.
    count: usize,
    answer: &'static str,
    pub step: Step,
    /// What is asked of the library: dropped with the dialog.
    pub asking: Option<Task<()>>,
    theme: Theme,
}

impl EventEmitter<ChooseEvent> for Choose {}

impl Focusable for Choose {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Choose {
    /// `answer`: what the button does.
    pub fn new(
        title: impl Into<SharedString>,
        answer: &'static str,
        step: Step,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Choose {
        Choose {
            focus: cx.focus_handle(),
            title: title.into(),
            about: SharedString::default(),
            changes: Vec::new(),
            count: 0,
            answer,
            step,
            asking: None,
            theme,
        }
    }

    pub fn offer(&mut self, about: impl Into<SharedString>, mut changes: Vec<Change>, cx: &mut Context<Self>) {
        self.asking = None;
        self.count = changes.len();
        changes.truncate(HELD);
        (self.about, self.changes, self.step) = (about.into(), changes, Step::Ready);
        cx.notify();
    }

    fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn chosen(&self) -> Vec<usize> {
        self.changes.iter().enumerate().filter(|(_, change)| change.on).map(|(at, _)| at).collect()
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let chosen = self.chosen();
        if self.asking.is_none() && !self.writing() && !chosen.is_empty() {
            cx.emit(ChooseEvent::Apply(chosen));
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.writing() {
            cx.emit(ChooseEvent::Cancel);
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let rows = self.changes.iter().enumerate().map(|(at, change)| {
            let words = div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(change.name.clone()))
                .children(change.was.clone().map(|was| {
                    aside(format!("{} {was}", tr("Now:", "Actuellement :")), t)
                        .debug_selector(move || format!("choose-was-{at}"))
                }))
                .child(div().text_size(t.font_small()).child(change.now.clone()));
            let knob = knob(format!("choose-{at}"), change.on, t).on_click(cx.listener(move |this, _, _, cx| {
                if !this.writing() {
                    this.changes[at].on = !this.changes[at].on;
                    cx.notify();
                }
            }));
            div().flex().items_center().gap(t.px(12.)).child(words).child(knob)
        });
        let every = self.changes.iter().all(|change| change.on);
        let all = (self.changes.len() > 1).then(|| {
            let label = if every { tr("None", "Aucune") } else { tr("All", "Toutes") };
            div().flex().child(pick("choose-all", label, false, t).on_click(cx.listener(move |this, _, _, cx| {
                if !this.writing() {
                    this.changes.iter_mut().for_each(|change| change.on = !every);
                    cx.notify();
                }
            })))
        });
        let more = (self.count > self.changes.len()).then(|| {
            let first = tr(
                "The first {} of {all}: open this again for the others.",
                "Les {} premières sur {all} : rouvrez cette fenêtre pour les autres.",
            );
            aside(first.replace("{}", &number(self.changes.len())).replace("{all}", &number(self.count)), t)
        });
        div()
            .flex()
            .flex_col()
            .gap(t.px(12.))
            .when(!self.about.is_empty(), |d| d.child(div().text_color(t.soft).child(self.about.clone())))
            .children(all)
            .children(rows)
            .children(more)
    }
}

impl Render for Choose {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let (busy, count) = (self.writing(), self.chosen().len());
        let answer = if count > 0 { format!("{} ({})", self.answer, number(count)) } else { self.answer.into() };
        let buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), false, busy, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-confirm", answer, true, busy || count == 0, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        frame("choose", self.title.clone(), self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
