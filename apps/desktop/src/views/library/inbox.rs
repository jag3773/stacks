//! What waits to be filed: the files of the inbox folder, and the key that opens one.

use gpui::{Context, EventEmitter, FocusHandle, Focusable, ScrollHandle, Window, div, prelude::*};
use logic::lang::tr;
use store::VaultPath;

use super::dialog::{Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss, Next, Prev},
};

pub enum InboxEvent {
    Open(VaultPath),
    /// To the setting that names the folder.
    ChooseFolder,
    Cancel,
}

/// Rows that are drawn.
const SHOWN: usize = 200;

pub struct InboxList {
    focus: FocusHandle,
    /// The inbox folder; `None`: no setting names one.
    pub folder: Option<VaultPath>,
    pub items: Vec<VaultPath>,
    at: usize,
    pub step: Step,
    scroll: ScrollHandle,
    theme: Theme,
}

impl EventEmitter<InboxEvent> for InboxList {}

impl Focusable for InboxList {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl InboxList {
    pub fn new(folder: Option<VaultPath>, theme: Theme, cx: &mut Context<Self>) -> InboxList {
        let reading = tr("Reading the folder", "Lecture du dossier").to_string();
        let step = if folder.is_some() { Step::Loading(reading) } else { Step::Idle };
        let scroll = ScrollHandle::new();
        InboxList { focus: cx.focus_handle(), folder, items: Vec::new(), at: 0, step, scroll, theme }
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.items.len().min(SHOWN).saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        self.scroll.scroll_to_item(self.at);
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.items.get(self.at) {
            Some(item) => cx.emit(InboxEvent::Open(item.clone())),
            None if self.folder.is_none() => cx.emit(InboxEvent::ChooseFolder),
            None => cx.emit(InboxEvent::Cancel),
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let t = self.theme;
        let Some(folder) = &self.folder else {
            let none = tr(
                "No folder is chosen for the inbox. Put PDFs and clipped pages in one, and the library files them for you.",
                "Aucun dossier n'est choisi pour la boîte de réception. Déposez-y des PDF et des pages : la bibliothèque les range pour vous.",
            );
            return div().debug_selector(|| "inbox-no-folder".into()).child(none).into_any_element();
        };
        if self.items.is_empty() {
            let empty = tr("Nothing waits to be filed in", "Rien n'attend d'être rangé dans");
            let said = matches!(self.step, Step::Ready).then(|| format!("{empty} « {folder} »"));
            return div().debug_selector(|| "inbox-empty".into()).children(said).into_any_element();
        }
        let rows = self.items.iter().take(SHOWN).enumerate().map(|(at, item)| {
            let on = at == self.at;
            div()
                .id(("inbox-item", at))
                .debug_selector(move || format!("inbox-item-{at}"))
                .flex_none()
                .h(t.px(34.))
                .px(t.px(10.))
                .flex()
                .items_center()
                .gap(t.px(10.))
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(div().flex_1().min_w_0().truncate().child(item.stem().to_string()))
                .child(div().flex_none().text_size(t.font_small()).text_color(t.soft).child(kind(item)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.at = at;
                    this.confirm(cx);
                }))
        });
        let more = self.items.len().saturating_sub(SHOWN);
        div()
            .id("inbox-items")
            .max_h(t.px(360.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .children(rows)
            .when(more > 0, |d| {
                d.child(format!("{} {} {}", tr("and", "et"), logic::lang::number(more), tr("more", "de plus")))
            })
            .into_any_element()
    }
}

fn kind(item: &VaultPath) -> String {
    match item.extension().as_str() {
        "md" => tr("clipped page or note", "page ou note").into(),
        other => other.to_uppercase(),
    }
}

impl Render for InboxList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let main = match (&self.folder, self.items.is_empty()) {
            (None, _) => Some(tr("Choose a folder", "Choisir un dossier")),
            (_, false) => Some(tr("Open", "Ouvrir")),
            _ => None,
        };
        let mut buttons = vec![
            button("dialog-cancel", tr("Close", "Fermer"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(InboxEvent::Cancel)))
                .into_any_element(),
        ];
        buttons.extend(main.map(|main| {
            button("dialog-confirm", main, true, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element()
        }));
        let title = tr("Inbox", "Boîte de réception");
        frame("inbox", title, self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(InboxEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}
