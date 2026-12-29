//! « New reference »: a source whose identifier nobody has, described by hand.

use ::library::{
    identifiers::detect_identifier,
    manual::{MANUAL_TYPES, ManualInput},
};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::{lang::tr, path::VaultPath};

use super::{
    dialog::{Step, button, frame, label, labelled},
    lines::{Lines, LinesEvent},
    parts::pick,
};
use crate::{
    ui::theme::Theme,
    views::{
        field::{Field, FieldEvent},
        palette::{Confirm, ConfirmAside, Dismiss},
    },
};

pub enum NewReferenceEvent {
    Create(ManualInput),
    /// The note the library has already.
    Open(VaultPath),
    Cancel,
}

/// What the form begins with.
#[derive(Default)]
pub struct Known {
    pub title: String,
    pub identifier: String,
    pub author: String,
}

impl Known {
    /// `typed` was given to « Add source »: an identifier, or a title.
    pub fn typed(typed: &str, author: &str) -> Known {
        let known = detect_identifier(typed).is_some() || (!typed.is_empty() && !typed.contains(' '));
        let (title, identifier) = if known { ("", typed) } else { (typed, "") };
        Known { title: title.into(), identifier: identifier.into(), author: author.into() }
    }
}

pub struct NewReference {
    card: FocusHandle,
    kind: &'static str,
    title: Entity<Field>,
    authors: Entity<Lines>,
    date: Entity<Field>,
    identifier: Entity<Field>,
    /// The note the library has of this source: nothing was filed.
    there: Option<VaultPath>,
    pub step: Step,
    theme: Theme,
}

impl EventEmitter<NewReferenceEvent> for NewReference {}

impl Focusable for NewReference {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.title.focus_handle(cx)
    }
}

impl NewReference {
    pub fn new(known: &Known, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> NewReference {
        let (title, identifier) = (&known.title, &known.identifier);
        let mut field = |text: &str| {
            let field = cx.new(|cx| Field::new(text, theme, cx).scrolling().in_form());
            cx.subscribe(&field, |this: &mut NewReference, _, event, cx| match event {
                FieldEvent::Changed => this.changed(cx),
                FieldEvent::Done => this.confirm(cx),
                FieldEvent::Cancel => this.cancel(cx),
            })
            .detach();
            field
        };
        let (title, date, identifier) = (field(title), field(""), field(identifier));
        let name = tr("Authors, one to a line", "Auteurs, un par ligne");
        let authors = cx.new(|cx| Lines::new(&known.author, name, "", theme, window, cx));
        cx.subscribe(&authors, |this, _, event, cx| match event {
            LinesEvent::Changed => this.changed(cx),
            LinesEvent::Cancel => this.cancel(cx),
        })
        .detach();
        let card = cx.focus_handle();
        let (kind, there, step) = (MANUAL_TYPES[0].0, None, Step::Idle);
        NewReference { card, kind, title, authors, date, identifier, there, step, theme }
    }

    /// The library has the source in `note`: said in the form, which keeps what was typed.
    pub fn is_there(&mut self, note: VaultPath, citekey: &str, cx: &mut Context<Self>) {
        let there = logic::lang::colon(tr("Already in your library", "Déjà dans votre bibliothèque"), citekey);
        let next = tr(
            "Nothing was filed. Open that note, or correct the identifier.",
            "Rien n'a été rangé. Ouvrez cette note, ou corrigez l'identifiant.",
        );
        (self.there, self.step) = (Some(note), Step::Failed(format!("{there}. {next}")));
        cx.notify();
    }

    fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.writing() {
            (self.there, self.step) = (None, Step::Idle);
            cx.notify();
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.writing() {
            return;
        }
        let text = |field: &Entity<Field>| field.read(cx).text().to_string();
        let input = ManualInput {
            kind: self.kind.into(),
            title: text(&self.title),
            authors: self.authors.read(cx).text(cx),
            date: text(&self.date),
            identifier: text(&self.identifier),
        };
        cx.emit(NewReferenceEvent::Create(input));
    }

    /// Also while the source is filed, which may wait for an import: a message then says what came of it.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(NewReferenceEvent::Cancel);
    }
}

impl Render for NewReference {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let kinds = MANUAL_TYPES.iter().map(|&(kind, en, fr)| {
            pick(format!("reference-kind-{kind}"), tr(en, fr), self.kind == kind, t).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.kind = kind;
                    this.changed(cx);
                },
            ))
        });
        let kinds = div()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .child(label("Type", t))
            .child(div().flex().flex_wrap().gap(t.px(6.)).children(kinds));
        let date = tr("Year or date", "Année ou date");
        let identifier = tr("ISBN, DOI or web address, if it has one", "ISBN, DOI ou adresse web, s'il y en a");
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(kinds)
            .child(labelled("reference-title", tr("Title", "Titre"), "", &self.title, t, window, cx))
            .child(self.authors.clone())
            .child(labelled("reference-date", date, "1998", &self.date, t, window, cx))
            .child(labelled("reference-identifier", identifier, "", &self.identifier, t, window, cx));
        let busy = self.writing();
        let leave = if busy { tr("Close", "Fermer") } else { tr("Cancel", "Annuler") };
        let mut buttons = vec![
            button("dialog-cancel", leave, false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-confirm", tr("File in library", "Ranger dans la bibliothèque"), true, busy, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        if let Some(note) = self.there.clone() {
            let open = button("reference-open", tr("Open that note", "Ouvrir cette note"), false, false, t)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(NewReferenceEvent::Open(note.clone()))));
            buttons.insert(1, open.into_any_element());
        }
        let title = tr("New reference", "Nouvelle référence");
        frame("new-reference", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
