//! « Insert citation »: the sources of the library, looked for as one types, one or several of them, then the page of
//! each if the settings ask for it.

use ::library::cite::CiteChoice;
use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Task, Window, prelude::*};
use logic::lang::{plural, tr};

use super::dialog::{Step, button, frame};
use crate::{
    ui::{keys, theme::Theme},
    views::{
        editor::Citable,
        field::{Field, FieldEvent},
        palette::{Confirm, ConfirmAside, Dismiss, Next, Prev},
    },
};

pub enum CiteEvent {
    /// The words to look for changed.
    Search,
    Insert(Vec<CiteChoice>),
    Cancel,
}

pub struct Cite {
    card: FocusHandle,
    pub(super) search: Entity<Field>,
    pub(super) found: Vec<Citable>,
    /// The words `found` answers.
    answered: Option<String>,
    pub(super) at: usize,
    /// The arrows moved the choice since the list came.
    moved: bool,
    pub(super) scroll: ScrollHandle,
    pub(super) picked: Vec<Citable>,
    /// The page of each source picked, once they are asked for.
    pub(super) pages: Vec<Entity<Field>>,
    pub(super) ask: bool,
    pub step: Step,
    /// The search: another one takes its place.
    pub asking: Option<Task<()>>,
    pub(super) theme: Theme,
}

impl EventEmitter<CiteEvent> for Cite {}

impl Focusable for Cite {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.pages.first().unwrap_or(&self.search).focus_handle(cx)
    }
}

impl Cite {
    /// `ask`: the page of each source is asked for before they are cited.
    pub fn new(ask: bool, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> Cite {
        let search = cx.new(|cx| Field::new("", theme, cx).scrolling().in_form());
        cx.subscribe_in(&search, window, |this, _, event, window, cx| match event {
            FieldEvent::Changed => cx.emit(CiteEvent::Search),
            FieldEvent::Done => this.confirm(window, cx),
            FieldEvent::Cancel => cx.emit(CiteEvent::Cancel),
        })
        .detach();
        Cite {
            card: cx.focus_handle(),
            search,
            found: Vec::new(),
            answered: None,
            at: 0,
            moved: false,
            scroll: ScrollHandle::new(),
            picked: Vec::new(),
            pages: Vec::new(),
            ask,
            step: Step::Idle,
            asking: None,
            theme,
        }
    }

    /// Only the page of a source already chosen.
    pub fn page_of(source: Citable, theme: Theme, window: &mut Window, cx: &mut Context<Self>) -> Cite {
        let mut cite = Cite::new(true, theme, window, cx);
        cite.picked.push(source);
        cite.ask_pages(window, cx);
        cite
    }

    pub fn query(&self, cx: &gpui::App) -> String {
        self.search.read(cx).text().trim().to_string()
    }

    /// The answer to `query`; an old one is left.
    pub fn answer(&mut self, query: String, found: Vec<Citable>, cx: &mut Context<Self>) {
        if query != self.query(cx) {
            return;
        }
        self.step = match (found.is_empty(), query.is_empty()) {
            (false, _) => Step::Ready,
            (true, true) => {
                Step::Failed(tr("No reference has a citekey yet", "Aucune référence n'a encore de clé").into())
            }
            (true, false) => Step::Failed(tr("No reference matches", "Aucune référence ne correspond").into()),
        };
        (self.answered, self.found, self.at, self.moved) = (Some(query), found, 0, false);
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Enter takes the source the choice is on. Not when others were picked and nothing more is looked for: it cites
    /// those.
    pub(super) fn aims(&self, cx: &gpui::App) -> bool {
        self.moved || self.picked.is_empty() || !self.query(cx).is_empty()
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        if self.aims(cx) {
            self.at = self.at.saturating_add_signed(by).min(self.found.len().saturating_sub(1));
        }
        self.moved = true;
        self.scroll.scroll_to_item(self.at);
        cx.notify();
    }

    /// The source on which the choice is, if the list answers what is typed.
    pub(super) fn pick(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.found.get(self.at).filter(|_| self.answered.as_ref() == Some(&self.query(cx))).cloned();
        let Some(source) = chosen else { return false };
        if !self.picked.iter().any(|picked| picked.key == source.key) {
            self.picked.push(source);
        }
        true
    }

    /// One more source, and the search goes on.
    pub(super) fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages.is_empty() {
            return self.confirm(window, cx);
        }
        if self.pick(cx) {
            self.search.update(cx, |search, cx| search.clear(cx));
            window.focus(&self.search.focus_handle(cx), cx);
            cx.emit(CiteEvent::Search);
            cx.notify();
        }
    }

    /// Enter: the source chosen, with those picked before; those alone when nothing is typed.
    pub(super) fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages.is_empty() {
            return self.insert(cx);
        }
        if self.aims(cx) && !self.pick(cx) {
            return;
        }
        if self.ask { self.ask_pages(window, cx) } else { self.insert(cx) }
    }

    pub(super) fn ask_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        for _ in 0..self.picked.len() {
            let page = cx.new(|cx| Field::new("", theme, cx).scrolling().in_form());
            cx.subscribe(&page, |this, _, event, cx| match event {
                FieldEvent::Changed => {}
                FieldEvent::Done => this.insert(cx),
                FieldEvent::Cancel => cx.emit(CiteEvent::Cancel),
            })
            .detach();
            self.pages.push(page);
        }
        self.step = Step::Ready;
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    pub(super) fn insert(&mut self, cx: &mut Context<Self>) {
        let page = |at: usize| self.pages.get(at).map(|page| page.read(cx).text().trim().to_string());
        let choices = self.picked.iter().enumerate();
        let choices = choices.map(|(at, source)| source.choice(page(at).filter(|page| !page.is_empty()))).collect();
        cx.emit(CiteEvent::Insert(choices));
    }
}

impl Render for Cite {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let paging = !self.pages.is_empty();
        let body = if paging { self.pages_page(window, cx) } else { self.list(window, cx) };
        let off = !paging && self.found.is_empty() && self.picked.is_empty();
        let more = format!("{} {}", tr("Add another", "En ajouter une autre"), keys::of(cx, &ConfirmAside));
        let mut buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(CiteEvent::Cancel)))
                .into_any_element(),
        ];
        if !paging {
            let button = button("cite-more", more, false, self.found.is_empty(), t);
            buttons.push(button.on_click(cx.listener(|this, _, window, cx| this.add(window, cx))).into_any_element());
        }
        buttons.push(
            button("dialog-confirm", tr("Cite", "Citer"), true, off, t)
                .on_click(cx.listener(|this, _, window, cx| this.confirm(window, cx)))
                .into_any_element(),
        );
        let title = match paging {
            true => plural(self.picked.len(), ("Page to cite", "Page à citer"), ("Pages to cite", "Pages à citer")),
            false => tr("Insert citation", "Insérer une citation"),
        };
        frame("cite", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, window, cx| this.confirm(window, cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, window, cx| this.add(window, cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(CiteEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}
