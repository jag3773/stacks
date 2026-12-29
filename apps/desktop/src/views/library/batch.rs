//! « Batch edit »: which sources, what to do to them, and what that will change (`batch_preview.rs`). Any change of a
//! choice asks for the preview again, and only what it shows is done.

use ::library::{
    batch::{BatchAction, BatchPlan, collection_link},
    batch_actions::BatchScope,
};
use gpui::{Context, Div, Entity, EventEmitter, FocusHandle, Focusable, Task, Window, div, prelude::*};
use logic::{
    lang::{number, plural, tr},
    path::VaultPath,
};

use super::{
    batch_preview,
    dialog::{Step, button, frame, label, labelled},
    parts::{aside, pick},
};
use crate::{
    ui::theme::Theme,
    views::{
        field::{Field, FieldEvent},
        palette::{Confirm, Dismiss},
    },
};

pub enum BatchEvent {
    /// Say what this would do.
    Plan(Vec<VaultPath>, BatchAction),
    Apply(Vec<VaultPath>, BatchAction),
    Cancel,
}

/// The actions, without what they give.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed {
    Status,
    Add,
    Remove,
    Citekey,
    Complete,
}

const DEEDS: [Deed; 5] = [Deed::Status, Deed::Add, Deed::Remove, Deed::Citekey, Deed::Complete];

pub struct Batch {
    card: FocusHandle,
    scopes: Vec<BatchScope>,
    at: usize,
    deed: Deed,
    statuses: Vec<String>,
    /// The status that also sends the PDF to the tablet, when there is a tablet folder.
    pub sends: Option<String>,
    status: usize,
    collection: Entity<Field>,
    plan: Option<BatchPlan<VaultPath>>,
    pub step: Step,
    /// The preview under way: a new choice drops it.
    pub asking: Option<Task<()>>,
    theme: Theme,
}

impl EventEmitter<BatchEvent> for Batch {}

impl Focusable for Batch {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.card.clone()
    }
}

impl Batch {
    /// `scopes` come with `offer`; `collection` is the one to propose, `status` the one the notes have.
    pub fn new(statuses: Vec<String>, collection: &str, theme: Theme, cx: &mut Context<Self>) -> Batch {
        let collection = cx.new(|cx| Field::new(collection, theme, cx).scrolling().in_form());
        cx.subscribe(&collection, |this, _, event, cx| match event {
            FieldEvent::Changed => this.replan(cx),
            FieldEvent::Done => this.confirm(cx),
            FieldEvent::Cancel => cx.emit(BatchEvent::Cancel),
        })
        .detach();
        Batch {
            card: cx.focus_handle(),
            scopes: Vec::new(),
            at: 0,
            deed: Deed::Status,
            statuses,
            sends: None,
            status: 0,
            collection,
            plan: None,
            step: Step::Loading(tr("Looking at the notes", "Lecture des notes").into()),
            asking: None,
            theme,
        }
    }

    /// Proposes the status that comes after this one, for notes that have it.
    pub fn after(&mut self, status: Option<&str>) {
        let at = status.and_then(|status| self.statuses.iter().position(|s| s == status));
        self.status = at.map_or(0, |at| (at + 1).min(self.statuses.len() - 1));
    }

    pub fn offer(&mut self, scopes: Vec<BatchScope>, cx: &mut Context<Self>) {
        self.scopes = scopes;
        self.replan(cx);
    }

    pub fn planned(&mut self, plan: BatchPlan<VaultPath>, cx: &mut Context<Self>) {
        (self.asking, self.plan, self.step) = (None, Some(plan), Step::Ready);
        cx.notify();
    }

    /// The action chosen, once it is whole.
    fn action(&self, cx: &gpui::App) -> Option<BatchAction> {
        let link = || Some(collection_link(self.collection.read(cx).text())).filter(|link| !link.is_empty());
        Some(match self.deed {
            Deed::Status => BatchAction::Status(self.statuses.get(self.status)?.clone()),
            Deed::Add => BatchAction::AddCollection(link()?),
            Deed::Remove => BatchAction::RemoveCollection(link()?),
            Deed::Citekey => BatchAction::RegenerateCitekey,
            Deed::Complete => BatchAction::Complete,
        })
    }

    fn replan(&mut self, cx: &mut Context<Self>) {
        (self.asking, self.plan, self.step) = (None, None, Step::Idle);
        if let (Some(scope), Some(action)) = (self.scopes.get(self.at), self.action(cx)) {
            cx.emit(BatchEvent::Plan(scope.files.clone(), action));
        }
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let todo: Vec<VaultPath> = self.plan.iter().flat_map(BatchPlan::todo).cloned().collect();
        if let Some(action) = self.action(cx).filter(|_| !todo.is_empty()) {
            cx.emit(BatchEvent::Apply(todo, action));
        }
    }

    fn picks(
        &self,
        id: &'static str,
        name: &'static str,
        choices: impl Iterator<Item = (String, bool)>,
        act: fn(&mut Batch, usize),
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let pills = choices.enumerate().map(|(at, (said, on))| {
            pick(format!("{id}-{at}"), said, on, t).on_click(cx.listener(move |this, _, _, cx| {
                act(this, at);
                this.replan(cx);
            }))
        });
        let pills: Vec<_> = pills.collect();
        let pills = div().flex().flex_wrap().gap(t.px(6.)).children(pills);
        div().flex().flex_col().gap(t.px(6.)).child(label(name, t)).child(pills)
    }

    fn body(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let scopes = self.scopes.iter().enumerate();
        let scopes = scopes.map(|(at, s)| (format!("{} ({})", s.label, number(s.files.len())), at == self.at));
        let deeds = DEEDS.iter().map(|deed| (said(*deed).to_string(), *deed == self.deed));
        let with = match self.deed {
            Deed::Status if self.statuses.is_empty() => {
                Some(aside(tr("The settings name no status.", "Les réglages ne nomment aucun statut."), t))
            }
            Deed::Status => {
                let statuses = self.statuses.iter().enumerate().map(|(at, s)| (s.clone(), at == self.status));
                Some(self.picks("batch-status", tr("Status", "Statut"), statuses, |this, at| this.status = at, cx))
            }
            Deed::Add | Deed::Remove => {
                let name = tr("Collection", "Collection");
                let field = labelled("batch-collection", name, "[[Climate]]", &self.collection, t, window, cx);
                Some(field.child(aside(
                    tr(
                        "The name of its note, which may not exist yet.",
                        "Le nom de sa note, qui peut ne pas exister encore.",
                    ),
                    t,
                )))
            }
            Deed::Citekey | Deed::Complete => None,
        };
        let action = self.action(cx);
        let sends = matches!(&action, Some(BatchAction::Status(s)) if Some(s) == self.sends.as_ref());
        div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(self.picks("batch-scope", "Notes", scopes, |this, at| this.at = at, cx))
            .child(self.picks("batch-deed", "Action", deeds, |this, at| this.deed = DEEDS[at], cx))
            .children(with)
            .children(action.and_then(|action| batch_preview::cautions(&action, sends, t)))
            .children(self.plan.as_ref().map(|plan| batch_preview::lists(plan, t)))
    }
}

fn said(deed: Deed) -> &'static str {
    let empty = String::new;
    match deed {
        Deed::Status => BatchAction::Status(empty()).label(),
        Deed::Add => BatchAction::AddCollection(empty()).label(),
        Deed::Remove => BatchAction::RemoveCollection(empty()).label(),
        Deed::Citekey => BatchAction::RegenerateCitekey.label(),
        Deed::Complete => BatchAction::Complete.label(),
    }
}

impl Render for Batch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let count = self.plan.as_ref().map_or(0, |plan| plan.todo().count());
        let main = match count {
            0 => tr("Apply", "Appliquer").to_string(),
            n => format!(
                "{} {} {}",
                tr("Apply to", "Appliquer à"),
                number(n),
                plural(n, ("note", "note"), ("notes", "notes"))
            ),
        };
        let buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(BatchEvent::Cancel)))
                .into_any_element(),
            button("dialog-confirm", main, true, count == 0, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        let title = tr("Batch edit references", "Modifier des références par lot");
        let body = self.body(window, cx);
        frame("batch", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(BatchEvent::Cancel)))
    }
}

/// What tests ask of it.
#[cfg(test)]
impl Batch {
    pub fn shown(&self) -> Option<&BatchPlan<VaultPath>> {
        self.plan.as_ref()
    }

    pub fn labels(&self) -> Vec<String> {
        self.scopes.iter().map(|scope| scope.label.clone()).collect()
    }
}
