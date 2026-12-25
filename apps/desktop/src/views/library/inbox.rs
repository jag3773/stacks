//! What waits to be filed: the files of the inbox folder, why one is still there, and what files it.

use gpui::{Context, EventEmitter, FocusHandle, Focusable, ScrollHandle, Window, div, prelude::*};
use logic::lang::{quoted, tr};
use store::VaultPath;

use super::dialog::{Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, ConfirmAside, Dismiss, Next, Prev},
};

pub enum InboxEvent {
    /// Files these now; `None`: all there are.
    File(Option<Vec<VaultPath>>),
    /// Its source is described by hand.
    ByHand(VaultPath),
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
    /// Each with why it stayed, if it was tried.
    items: Vec<(VaultPath, Option<String>)>,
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

    pub fn set_items(&mut self, items: Vec<(VaultPath, Option<String>)>, cx: &mut Context<Self>) {
        // The one chosen stays chosen when others leave.
        let chosen = self.items.get(self.at).map(|(item, _)| item.clone());
        let at = chosen.and_then(|chosen| items.iter().position(|(item, _)| *item == chosen));
        self.at = at.unwrap_or(self.at).min(items.len().min(SHOWN).saturating_sub(1));
        self.items = items;
        if !self.writing() {
            self.step = Step::Ready;
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn items(&self) -> &[(VaultPath, Option<String>)] {
        &self.items
    }

    fn writing(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn chosen(&self) -> Option<&VaultPath> {
        self.items.get(self.at).map(|(item, _)| item).filter(|_| !self.writing())
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.items.len().min(SHOWN).saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        self.scroll.scroll_to_item(self.at);
        cx.notify();
    }

    /// Enter: the chosen one is filed.
    fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.chosen() {
            Some(item) => cx.emit(InboxEvent::File(Some(vec![item.clone()]))),
            None if self.folder.is_none() => cx.emit(InboxEvent::ChooseFolder),
            None if self.items.is_empty() => cx.emit(InboxEvent::Cancel),
            None => {}
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let Some(item) = self.chosen() {
            cx.emit(InboxEvent::Open(item.clone()));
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
            let said = matches!(self.step, Step::Ready).then(|| format!("{empty} {}", quoted(folder)));
            return div().debug_selector(|| "inbox-empty".into()).children(said).into_any_element();
        }
        let rows = self.items.iter().take(SHOWN).enumerate().map(|(at, (item, why))| {
            let on = at == self.at;
            div()
                .id(("inbox-item", at))
                .debug_selector(move || format!("inbox-item-{at}"))
                .flex_none()
                .px(t.px(10.))
                .py(t.px(7.))
                .flex()
                .flex_col()
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(t.px(10.))
                        .child(div().flex_1().min_w_0().truncate().child(item.stem().to_string()))
                        .child(div().flex_none().text_size(t.font_small()).text_color(t.soft).child(kind(item))),
                )
                .children(why.clone().map(|why| {
                    let line = div().debug_selector(move || format!("inbox-why-{at}"));
                    line.text_size(t.font_small()).text_color(t.soft).child(why)
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.at = at;
                    cx.notify();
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
        let mut buttons = vec![
            button("dialog-cancel", tr("Close", "Fermer"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(InboxEvent::Cancel)))
                .into_any_element(),
        ];
        if self.folder.is_none() {
            let choose = button("dialog-confirm", tr("Choose a folder", "Choisir un dossier"), true, false, t);
            buttons.push(choose.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))).into_any_element());
        } else if !self.items.is_empty() {
            let off = self.writing();
            let open = button("inbox-open", tr("Open", "Ouvrir"), false, off, t);
            buttons.push(open.on_click(cx.listener(|this, _, _, cx| this.open(cx))).into_any_element());
            // A clipped page is a note: it is opened, and given its address there.
            if let Some(item) = self.chosen().filter(|item| !item.is_note()).cloned() {
                let hand = button("inbox-by-hand", tr("Enter by hand", "Saisir à la main"), false, false, t);
                let hand = hand.on_click(cx.listener(move |_, _, _, cx| cx.emit(InboxEvent::ByHand(item.clone()))));
                buttons.push(hand.into_any_element());
            }
            let all = button("inbox-all", tr("File all", "Tout ranger"), false, off, t);
            buttons.push(
                all.on_click(cx.listener(move |_, _, _, cx| {
                    if !off {
                        cx.emit(InboxEvent::File(None));
                    }
                }))
                .into_any_element(),
            );
            let file = button("dialog-confirm", tr("File it now", "Ranger maintenant"), true, off, t);
            buttons.push(file.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))).into_any_element());
        }
        let title = tr("Inbox", "Boîte de réception");
        frame("inbox", title, self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &ConfirmAside, _, cx| this.open(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(InboxEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}
