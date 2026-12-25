//! « Add source »: an identifier, a web address or a title, what was found for it, and the button that files it.

use ::library::{
    identifiers::{Identifier, IdentifierKind, detect_identifier},
    metadata::types::ReferenceData,
};
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Task, Window, div, prelude::*};
use logic::lang::tr;
use store::VaultPath;

use super::dialog::{Step, button, frame, labelled};
use crate::{
    ui::theme::Theme,
    views::{
        field::{Field, FieldEvent},
        palette::{Confirm, Dismiss},
    },
};

/// What is looked up.
#[derive(Clone, Debug, PartialEq)]
pub enum Sought {
    Known(Identifier),
    /// A book, by its title and its first author, who may be missing.
    Book {
        title: String,
        author: String,
    },
}

pub enum AddEvent {
    LookUp(Sought),
    /// Files what was found.
    File,
    ByHand,
    Open(VaultPath),
    Cancel,
}

/// The note a source would have. The name is chosen again when it is filed.
#[derive(Clone)]
pub struct Found {
    pub data: ReferenceData,
    pub path: String,
    pub properties: Vec<(String, String)>,
    /// The services that did not answer, when another did.
    pub silent: String,
}

/// What came of the lookup.
#[derive(Default)]
pub enum Answer {
    #[default]
    None,
    Found(Box<Found>),
    /// The library has it.
    Here(VaultPath),
}

pub struct Add {
    card: FocusHandle,
    field: Entity<Field>,
    author: Entity<Field>,
    pub step: Step,
    pub answer: Answer,
    /// The lookup: dropped with the dialog, or as soon as the text is another one.
    pub asking: Option<Task<()>>,
    theme: Theme,
}

impl EventEmitter<AddEvent> for Add {}

impl Focusable for Add {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Add {
    /// `text`: what the clipboard holds, when it is an identifier.
    pub fn new(text: &str, theme: Theme, cx: &mut Context<Self>) -> Add {
        let mut field = |text: &str| {
            let field = cx.new(|cx| Field::new(text, theme, cx).scrolling().in_form());
            field.update(cx, |field, cx| field.select_all(cx));
            cx.subscribe(&field, |this: &mut Add, _, event, cx| match event {
                FieldEvent::Changed => this.changed(cx),
                FieldEvent::Done => this.confirm(cx),
                FieldEvent::Cancel => this.cancel(cx),
            })
            .detach();
            field
        };
        let (field, author) = (field(text), field(""));
        let card = cx.focus_handle();
        Add { card, field, author, step: Step::Idle, answer: Answer::None, asking: None, theme }
    }

    pub fn text(&self, cx: &gpui::App) -> String {
        self.field.read(cx).text().trim().to_string()
    }

    /// What the text names; `None` when it is neither an identifier nor words.
    pub fn sought(&self, cx: &gpui::App) -> Option<Sought> {
        let text = self.text(cx);
        if let Some(id) = detect_identifier(&text) {
            return Some(Sought::Known(id));
        }
        // ponytail: a title of one word ("Walden") is taken for a mistyped identifier; entering it by hand works.
        let words = text.contains(' ') && text.chars().any(char::is_alphabetic) && !text.contains("://");
        let author = self.author.read(cx).text().trim().to_string();
        words.then_some(Sought::Book { title: text, author })
    }

    fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    /// The text is another one: what was asked or found for the last is dropped.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.writing() {
            (self.step, self.answer, self.asking) = (Step::Idle, Answer::None, None);
            cx.notify();
        }
    }

    /// Enter, or the main button: the next thing to do.
    fn confirm(&mut self, cx: &mut Context<Self>) {
        match (&self.step, &self.answer) {
            (Step::Running(_) | Step::Loading(_), _) => {}
            (_, Answer::Found(_)) => cx.emit(AddEvent::File),
            (_, Answer::Here(path)) => cx.emit(AddEvent::Open(path.clone())),
            (_, Answer::None) => match self.sought(cx) {
                Some(sought) => cx.emit(AddEvent::LookUp(sought)),
                None => {
                    let why = tr(
                        "This is not an ISBN, DOI, arXiv ID, PubMed ID or web address. Correct it, or enter the source by hand.",
                        "Ceci n'est ni un ISBN, ni un DOI, ni un numéro arXiv ou PubMed, ni une adresse web. Corrigez, ou saisissez la source à la main.",
                    );
                    self.step = Step::Failed(why.into());
                    cx.notify();
                }
            },
        }
    }

    /// Also while the source is filed, which may wait for an import: a message then says what came of it.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(AddEvent::Cancel);
    }

    /// The four steps, as far as they are done.
    fn steps(&self, cx: &gpui::App) -> gpui::Div {
        let t = self.theme;
        let kind = match self.sought(cx) {
            Some(Sought::Known(id)) => match id.kind {
                IdentifierKind::Isbn => tr("Recognized an ISBN", "ISBN reconnu"),
                IdentifierKind::Doi => tr("Recognized a DOI", "DOI reconnu"),
                IdentifierKind::Arxiv => tr("Recognized an arXiv ID", "Numéro arXiv reconnu"),
                IdentifierKind::Pmid => tr("Recognized a PubMed ID", "Numéro PubMed reconnu"),
                IdentifierKind::Url => tr("Recognized a web address", "Adresse web reconnue"),
            },
            Some(Sought::Book { .. }) => tr("Read as a book title", "Lu comme un titre de livre"),
            None => tr("Recognize it", "Reconnaître"),
        };
        let done = match (&self.answer, &self.step) {
            (Answer::Found(_), _) => 3,
            (Answer::Here(_), _) => 2,
            _ => usize::from(self.sought(cx).is_some()),
        };
        let said = |at: usize, before, after| if done > at { after } else { before };
        let labels = [
            kind,
            said(1, tr("Look it up", "Chercher"), tr("Looked it up", "Trouvé")),
            said(2, tr("Give it a citekey", "Lui donner une clé"), tr("Gave it a citekey", "Clé donnée")),
            tr("File it", "Ranger"),
        ];
        div().flex().gap(t.px(6.)).children(labels.into_iter().enumerate().map(|(at, label)| {
            let on = at < done;
            div()
                .debug_selector(move || format!("add-step-{at}-{}", if on { "done" } else { "left" }))
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(t.px(6.))
                .child(div().h(t.px(4.)).rounded_full().map(|d| match on {
                    true => d.bg(t.signal),
                    false => d.bg(t.code_bg),
                }))
                .child(div().text_size(t.font_small()).text_color(if on { t.text } else { t.soft }).child(label))
        }))
    }

    /// The note it would have.
    fn preview(&self, path: String, rows: Vec<(String, String)>) -> gpui::Div {
        let t = self.theme;
        let rows = rows.into_iter().map(|(name, value)| {
            // A link is told by its colour, as in the note.
            let ink = if value.contains("[[") { t.accent } else { t.text };
            div()
                .flex()
                .gap(t.px(10.))
                .child(div().w(t.px(110.)).flex_none().text_color(t.soft).child(name))
                .child(div().flex_1().min_w_0().line_clamp(3).text_color(ink).child(value))
        });
        let empty = rows.len() == 0;
        div()
            .debug_selector(|| "add-found".into())
            .rounded(t.large())
            .border_1()
            .border_color(t.border)
            .bg(t.panel)
            .font_family(t.mono)
            .text_size(t.font_small())
            .child(
                div()
                    .px(t.px(14.))
                    .py(t.px(9.))
                    .when(!empty, |d| d.border_b_1().border_color(t.border))
                    .text_color(t.soft)
                    .child(path),
            )
            .when(!empty, |d| d.child(div().px(t.px(14.)).py(t.px(12.)).flex().flex_col().gap(t.px(7.)).children(rows)))
    }
}

impl Render for Add {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let name = tr(
            "ISBN, DOI, arXiv ID, PubMed ID, web address or book title",
            "ISBN, DOI, numéro arXiv ou PubMed, adresse web ou titre de livre",
        );
        let title = matches!(self.sought(cx), Some(Sought::Book { .. }));
        let author = tr("First author, if you know it", "Premier auteur, si vous le connaissez");
        let (found, note) = match &self.answer {
            Answer::None => (None, None),
            Answer::Here(path) => {
                let here = tr("Already in your library", "Déjà dans votre bibliothèque").to_string();
                (Some(self.preview(path.to_string(), Vec::new())), Some(here))
            }
            Answer::Found(found) => {
                let silent = (!found.silent.is_empty()).then(|| found.silent.clone());
                (Some(self.preview(found.path.clone(), found.properties.clone())), silent)
            }
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(16.))
            .child(labelled("add-field", name, "", &self.field, t, window, cx).font_family(t.mono))
            .when(title, |d| d.child(labelled("add-author", author, "", &self.author, t, window, cx)))
            .child(self.steps(cx))
            .children(found)
            .children(note.map(|note| div().debug_selector(|| "add-note".into()).text_color(t.soft).child(note)));
        let (busy, asking) = (self.writing(), matches!(self.step, Step::Loading(_)));
        let main = match &self.answer {
            Answer::None => tr("Look up", "Chercher"),
            Answer::Here(_) => tr("Open", "Ouvrir"),
            Answer::Found(_) => tr("File in library", "Ranger dans la bibliothèque"),
        };
        let leave = if busy { tr("Close", "Fermer") } else { tr("Cancel", "Annuler") };
        let off = busy || asking || self.text(cx).is_empty();
        let buttons = vec![
            button("dialog-cancel", leave, false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-by-hand", tr("Enter by hand", "Saisir à la main"), false, busy, t)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.writing() {
                        cx.emit(AddEvent::ByHand);
                    }
                }))
                .into_any_element(),
            button("dialog-confirm", main, true, off, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        frame("add", tr("Add source", "Ajouter une source"), body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
