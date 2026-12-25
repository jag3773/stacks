//! The sources that several notes describe. Nothing is merged here: each group is reviewed in a dialog of its own.

use ::library::duplicates::{DuplicateGroup, shown_reason};
use gpui::{Context, EventEmitter, FocusHandle, Focusable, ScrollHandle, Task, Window, div, prelude::*};
use logic::lang::tr;

use super::{
    dialog::{Step, button, frame},
    parts::{aside, more},
};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss, Next, Prev},
};

/// Groups drawn; the others come up once these are merged.
const SHOWN: usize = 200;

pub enum DuplicatesEvent {
    Review(DuplicateGroup),
    Cancel,
}

pub struct Duplicates {
    focus: FocusHandle,
    groups: Vec<DuplicateGroup>,
    at: usize,
    scroll: ScrollHandle,
    pub step: Step,
    /// The search: dropped with the dialog.
    pub asking: Option<Task<()>>,
    theme: Theme,
}

impl EventEmitter<DuplicatesEvent> for Duplicates {}

impl Focusable for Duplicates {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Why the notes of a group match, one line for each pair.
pub fn reasons(group: &DuplicateGroup) -> impl Iterator<Item = String> {
    let many = group.paths.len() > 2;
    group.pairs.iter().map(move |pair| {
        let why = pair.reasons.iter().map(shown_reason).collect::<Vec<_>>().join(", ");
        match many {
            true => format!("{} {} {} · {why}", pair.a.stem(), tr("and", "et"), pair.b.stem()),
            false => why,
        }
    })
}

impl Duplicates {
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Duplicates {
        let step = Step::Loading(tr("Looking for duplicates", "Recherche des doublons").into());
        let (focus, scroll) = (cx.focus_handle(), ScrollHandle::new());
        Duplicates { focus, groups: Vec::new(), at: 0, scroll, step, asking: None, theme }
    }

    pub fn offer(&mut self, groups: Vec<DuplicateGroup>, cx: &mut Context<Self>) {
        (self.groups, self.at, self.step, self.asking) = (groups, 0, Step::Ready, None);
        cx.notify();
    }

    fn go(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.groups.len().min(SHOWN).saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
        self.scroll.scroll_to_item(self.at);
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        match self.groups.get(self.at) {
            Some(group) => cx.emit(DuplicatesEvent::Review(group.clone())),
            None if self.step == Step::Ready => cx.emit(DuplicatesEvent::Cancel),
            None => {}
        }
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::Div {
        let t = self.theme;
        let rows = self.groups.iter().take(SHOWN).enumerate().map(|(at, group)| {
            let on = at == self.at;
            let names: Vec<&str> = group.paths.iter().map(|path| path.stem()).collect();
            div()
                .id(("duplicates", at))
                .debug_selector(move || format!("duplicates-{at}"))
                .flex_none()
                .px(t.px(10.))
                .py(t.px(7.))
                .rounded(t.small())
                .cursor_pointer()
                .when(on, |d| d.bg(t.pill_tint()))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(names.join(", "))
                .children(reasons(group).map(|line| aside(line, t)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.at = at;
                    this.confirm(cx);
                }))
        });
        let about = tr(
            "Notes with the same DOI, ISBN or address, or the same title and year. Nothing is merged before you have seen what changes.",
            "Des notes qui ont le même DOI, le même ISBN ou la même adresse, ou le même titre et la même année. Rien n'est fusionné avant que vous ayez vu ce qui change.",
        );
        let none = self.groups.is_empty() && self.step == Step::Ready;
        let list = div()
            .id("duplicates-list")
            .max_h(t.px(360.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .children(rows)
            .children(more(self.groups.len(), SHOWN, t));
        div().flex().flex_col().gap(t.px(12.)).child(div().text_color(t.soft).child(about)).map(|d| match none {
            true => d.child(
                div().debug_selector(|| "duplicates-none".into()).child(tr("No duplicates found.", "Aucun doublon.")),
            ),
            false => d.child(list),
        })
    }
}

impl Render for Duplicates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let mut buttons = vec![
            button("dialog-cancel", tr("Close", "Fermer"), false, false, t)
                .on_click(cx.listener(|_, _, _, cx| cx.emit(DuplicatesEvent::Cancel)))
                .into_any_element(),
        ];
        if !self.groups.is_empty() {
            let review = button("dialog-confirm", tr("Review", "Examiner"), true, false, t);
            buttons.push(review.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))).into_any_element());
        }
        let title = tr("Duplicate references", "Références en double");
        frame("duplicates", title, self.body(cx), &self.step, buttons, &self.focus, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(DuplicatesEvent::Cancel)))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.go(1, cx)))
            .on_action(cx.listener(|this, _: &Prev, _, cx| this.go(-1, cx)))
    }
}

#[cfg(test)]
impl Duplicates {
    pub fn count(&self) -> usize {
        self.groups.len()
    }
}
