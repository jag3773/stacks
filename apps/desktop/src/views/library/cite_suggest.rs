//! « Insert citation »: the sources of the library, looked for as one types, one or several of them, then the page of
//! each if the settings ask for it.

use ::library::cite::CiteChoice;
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Focusable, Modifiers, ScrollHandle, Task, Window, div, prelude::*,
};
use logic::lang::{plural, tr};

use super::dialog::{Step, button, frame, labelled};
use crate::{
    ui::{
        keys::{self, context},
        theme::Theme,
        widgets::field_frame,
    },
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
    search: Entity<Field>,
    found: Vec<Citable>,
    /// The words `found` answers.
    answered: Option<String>,
    at: usize,
    /// The arrows moved the choice since the list came.
    moved: bool,
    scroll: ScrollHandle,
    picked: Vec<Citable>,
    /// The page of each source picked, once they are asked for.
    pages: Vec<Entity<Field>>,
    ask: bool,
    pub step: Step,
    /// The search: another one takes its place.
    pub asking: Option<Task<()>>,
    theme: Theme,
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
    fn aims(&self, cx: &gpui::App) -> bool {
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
    fn pick(&mut self, cx: &mut Context<Self>) -> bool {
        let chosen = self.found.get(self.at).filter(|_| self.answered.as_ref() == Some(&self.query(cx))).cloned();
        let Some(source) = chosen else { return false };
        if !self.picked.iter().any(|picked| picked.key == source.key) {
            self.picked.push(source);
        }
        true
    }

    /// One more source, and the search goes on.
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pages.is_empty() {
            return self.insert(cx);
        }
        if self.aims(cx) && !self.pick(cx) {
            return;
        }
        if self.ask { self.ask_pages(window, cx) } else { self.insert(cx) }
    }

    fn ask_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn insert(&mut self, cx: &mut Context<Self>) {
        let page = |at: usize| self.pages.get(at).map(|page| page.read(cx).text().trim().to_string());
        let choices = self.picked.iter().enumerate();
        let choices = choices.map(|(at, source)| source.choice(page(at).filter(|page| !page.is_empty()))).collect();
        cx.emit(CiteEvent::Insert(choices));
    }

    fn pages(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let help = tr(
            "Optional. A number is a page: 12 or 12-14. Or write the label: chap. 3, sec. 2.",
            "Facultatif. Un nombre est une page : 12 ou 12-14. Ou écrivez le repère : chap. 3, sec. 2.",
        );
        let pages = self.picked.iter().zip(&self.pages).enumerate().map(|(at, (source, page))| {
            let name = format!("{} · {}", tr("Page", "Page"), source.label());
            div().id(("cite-page", at)).child(labelled("cite-page", name, "12", page, t, window, cx))
        });
        div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .children(pages)
            .child(div().text_size(t.font_small()).text_color(t.soft).child(help))
    }

    fn list(&self, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let picked = self.picked.iter().enumerate().map(|(at, source)| {
            div()
                .id(("cite-picked", at))
                .debug_selector(move || format!("cite-picked-{at}"))
                .px(t.px(10.))
                .py(t.px(4.))
                .max_w_full()
                .truncate()
                .rounded(t.small())
                .border_1()
                .border_color(t.border)
                .bg(t.pill_tint())
                .cursor_pointer()
                .tab_index(0)
                .key_context(context::BUTTON)
                .focus(|s| s.border_color(t.accent))
                .child(format!("{} ×", source.detail_or_key()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.picked.remove(at);
                    window.focus(&this.search.focus_handle(cx), cx);
                    cx.notify();
                }))
        });
        let aims = self.aims(cx);
        let rows = self.found.iter().enumerate().map(|(at, source)| {
            let on = aims && at == self.at;
            let about = [&source.authors, &source.year, &source.key].into_iter().filter(|part| !part.is_empty());
            let about = about.map(String::as_str).collect::<Vec<_>>().join(" · ");
            div()
                .id(("cite-source", at))
                .debug_selector(move || format!("cite-source-{at}"))
                .px(t.px(10.))
                .py(t.px(6.))
                .flex()
                .flex_col()
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(div().truncate().child(source.label().to_string()))
                .child(div().text_size(t.font_small()).text_color(t.soft).truncate().child(about))
                .on_mouse_down(gpui::MouseButton::Left, |_, window, _| window.prevent_default())
                .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.at = at;
                    let Modifiers { control, platform, .. } = event.modifiers();
                    if control || platform || !this.pick(cx) {
                        this.add(window, cx);
                    } else if this.ask {
                        this.ask_pages(window, cx);
                    } else {
                        this.insert(cx);
                    }
                }))
        });
        let on = self.search.focus_handle(cx).is_focused(window);
        let hint = tr("Citekey, title, author or year", "Clé, titre, auteur ou année");
        let empty = self.search.read(cx).text().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(t.px(10.))
            .child(
                field_frame("cite-search", self.search.clone(), on, empty, hint, t).flex_none().w_full().h(t.px(36.)),
            )
            .when(!self.picked.is_empty(), |d| d.child(div().flex().flex_wrap().gap(t.px(6.)).children(picked)))
            .child(
                div()
                    .id("cite-list")
                    .max_h(t.px(320.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }
}

impl Render for Cite {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let paging = !self.pages.is_empty();
        let body = if paging { self.pages(window, cx) } else { self.list(window, cx) };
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
