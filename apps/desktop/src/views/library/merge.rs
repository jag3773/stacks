//! The notes of one source become one: which note stays, which value it keeps where they disagree
//! (`merge_table.rs`), and all the merge will change. The dialog stays while it is done, so that nobody types in them.

use std::collections::BTreeMap;

use ::library::{
    duplicates::{DuplicateGroup, MergeChoice, Ticket},
    merge::MergePlan,
};
use gpui::{Context, Div, EventEmitter, FocusHandle, Focusable, Task, Window, div, prelude::*};
use logic::{lang::tr, path::VaultPath};

use super::{
    dialog::{Step, button, frame, label},
    duplicates::reasons,
    parts::{aside, pick},
};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

pub enum MergeEvent {
    /// Say what merging the other notes into this one would do.
    Plan(VaultPath, Ticket),
    Merge(Vec<MergePlan>),
    Cancel,
    /// Left once the merge is asked for: it is given up if it waits for its turn, else it ends first.
    GiveUp,
}

pub struct Merge {
    pub(super) focus: FocusHandle,
    group: DuplicateGroup,
    choice: MergeChoice<Vec<MergePlan>>,
    /// The properties where another note's value was chosen, and the plan of that note.
    pub(super) taken: BTreeMap<String, usize>,
    pub step: Step,
    /// The preview under way: another choice drops it.
    pub asking: Option<Task<()>>,
    pub(super) theme: Theme,
}

impl EventEmitter<MergeEvent> for Merge {}

impl Focusable for Merge {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Merge {
    pub fn new(group: DuplicateGroup, theme: Theme, cx: &mut Context<Self>) -> Merge {
        Merge {
            focus: cx.focus_handle(),
            group,
            choice: MergeChoice::default(),
            taken: BTreeMap::new(),
            step: Step::Idle,
            asking: None,
            theme,
        }
    }

    pub fn others(&self, keep: &VaultPath) -> Vec<VaultPath> {
        self.group.paths.iter().filter(|path| *path != keep).cloned().collect()
    }

    pub fn keep(&mut self, note: VaultPath, cx: &mut Context<Self>) {
        if !self.writing() {
            self.taken.clear();
            let ticket = self.choice.keep(note.clone());
            self.step = Step::Loading(tr("Comparing the notes", "Comparaison des notes").into());
            cx.emit(MergeEvent::Plan(note, ticket));
            cx.notify();
        }
    }

    pub fn planned(&mut self, ticket: Ticket, plans: Result<Vec<MergePlan>, String>, cx: &mut Context<Self>) {
        match plans {
            Ok(plans) => {
                if self.choice.ready(ticket, plans) {
                    self.step = Step::Ready;
                }
            }
            Err(why) => self.step = Step::Failed(why),
        }
        self.asking = None;
        cx.notify();
    }

    pub(super) fn plans(&self) -> &[MergePlan] {
        self.choice.plan().map_or(&[], Vec::as_slice)
    }

    pub(super) fn kept(&self) -> Option<&VaultPath> {
        self.choice.kept()
    }

    /// The plans, with the values chosen.
    pub fn chosen(&self) -> Vec<MergePlan> {
        let mut plans = self.plans().to_vec();
        for (at, plan) in plans.iter_mut().enumerate() {
            plan.take = plan.conflicts.clone();
            plan.take.retain(|c| self.taken.get(&c.property) == Some(&at));
        }
        plans
    }

    pub(super) fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let plans = self.chosen();
        if self.step == Step::Ready && !plans.is_empty() {
            cx.emit(MergeEvent::Merge(plans));
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(if self.writing() { MergeEvent::GiveUp } else { MergeEvent::Cancel });
    }

    fn body(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let notes: Vec<_> = self
            .group
            .paths
            .iter()
            .enumerate()
            .map(|(at, note)| {
                let own = note.clone();
                pick(format!("merge-keep-{at}"), note.stem().to_string(), self.kept() == Some(note), t)
                    .on_click(cx.listener(move |this, _, _, cx| this.keep(own.clone(), cx)))
            })
            .collect();
        let about = match self.kept() {
            Some(_) => tr(
                "The others merge into it, then go to the trash.",
                "Les autres y sont fusionnées, puis vont à la corbeille.",
            ),
            None => tr(
                "None of these notes is named after its citekey: choose the one to keep.",
                "Aucune de ces notes ne porte le nom de sa clé : choisissez celle à garder.",
            ),
        };
        let keep = div()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .child(label(tr("Note to keep", "Note à garder"), t))
            .child(div().flex().flex_wrap().gap(t.px(6.)).children(notes))
            .child(aside(about, t));
        let changes = self.chosen().into_iter().map(|plan| {
            let title = format!("{} {} {}", plan.drop.stem(), tr("into", "dans"), plan.keep.stem());
            div()
                .flex()
                .flex_col()
                .gap(t.px(4.))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .children(plan.preview().into_iter().map(|line| div().child(line)))
        });
        div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .children(reasons(&self.group).map(|line| div().text_color(t.soft).child(line)))
            .child(keep)
            .children(self.table(cx))
            .children(changes)
    }
}

impl Render for Merge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let busy = self.writing();
        let buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-confirm", tr("Merge", "Fusionner"), true, busy || self.plans().is_empty(), t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        let title = tr("Merge duplicate references", "Fusionner des références en double");
        frame("merge", title, self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
