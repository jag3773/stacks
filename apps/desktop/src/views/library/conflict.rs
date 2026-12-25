//! A PDF that changed on the tablet and in the vault: which one to go on with. The other is kept beside it.

use ::library::roundtrip::{ConflictChoice, ConflictInfo, CopyInfo};
use gpui::{Context, Div, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::lang::{date_name, number, time_name, tr};

use super::dialog::{Step, button, frame};
use crate::{
    ui::theme::Theme,
    views::palette::{Confirm, Dismiss},
};

pub struct Conflict {
    focus: FocusHandle,
    info: ConflictInfo,
    theme: Theme,
}

impl EventEmitter<ConflictChoice> for Conflict {}

impl Focusable for Conflict {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} {}", tr("bytes", "octets")),
        1024..1_048_576 => format!("{} {}", number(bytes as usize / 1024), tr("KB", "Ko")),
        _ => format!("{:.1} {}", bytes as f64 / 1_048_576., tr("MB", "Mo")),
    }
}

fn when(ms: u64) -> String {
    let (year, month, day, hour, minute) = platform::clock::local_at((ms / 1000) as i64);
    format!("{} {}", date_name((year, month, day)), time_name((hour, minute)))
}

impl Conflict {
    pub fn new(info: ConflictInfo, theme: Theme, cx: &mut Context<Self>) -> Conflict {
        Conflict { focus: cx.focus_handle(), info, theme }
    }

    fn copy(&self, id: &'static str, name: &'static str, copy: &CopyInfo) -> Div {
        let t = self.theme;
        let count = match copy.annotations {
            Some(count) => number(count),
            None => tr("cannot be read", "illisible").into(),
        };
        let rows = [
            (tr("Changed", "Modifiée"), when(copy.stat.mtime_ms)),
            (tr("Size", "Taille"), size(copy.stat.size)),
            (tr("Highlights and comments", "Surlignages et commentaires"), count),
        ];
        let rows = rows.into_iter().map(|(what, value)| {
            div()
                .flex()
                .flex_wrap()
                .gap(t.px(6.))
                .child(div().text_color(t.soft).child(what))
                .child(div().debug_selector(move || format!("{id}-{what}")).child(value))
        });
        div()
            .flex_1()
            .min_w(t.px(200.))
            .p(t.px(12.))
            .flex()
            .flex_col()
            .gap(t.px(4.))
            .rounded(t.small())
            .bg(t.code_bg)
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
            .children(rows)
    }
}

impl Render for Conflict {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(12.))
            .child(format!(
                "{} {}",
                self.info.attachment.name(),
                tr(
                    "changed on the tablet and in the vault. Which copy do you want to go on with?",
                    "a changé sur la tablette et dans le coffre. Avec quelle copie voulez-vous continuer ?",
                )
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(t.px(12.))
                    .child(self.copy("conflict-tablet", tr("On the tablet", "Sur la tablette"), &self.info.tablet))
                    .child(self.copy("conflict-vault", tr("In the vault", "Dans le coffre"), &self.info.vault)),
            )
            .child(
                div()
                    .text_color(t.soft)
                    .child(tr("The other copy is kept beside it.", "L'autre copie est gardée à côté.")),
            );
        let choices = [
            ("dialog-cancel", tr("Decide later", "Décider plus tard"), ConflictChoice::Later),
            ("conflict-keep", tr("Keep the vault copy", "Garder celle du coffre"), ConflictChoice::Vault),
            ("conflict-take", tr("Use the tablet copy", "Prendre celle de la tablette"), ConflictChoice::Tablet),
        ];
        // No main button: neither copy is a better guess, and Enter chooses nothing.
        let buttons = choices.map(|(id, label, choice)| {
            button(id, label, false, false, t)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(choice)))
                .into_any_element()
        });
        let title = tr("Two copies of one PDF", "Deux copies d'un même PDF");
        frame("conflict", title, body, &Step::Ready, buttons.into(), &self.focus, t)
            .on_action(cx.listener(|_, _: &Confirm, _, _| {}))
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(ConflictChoice::Later)))
    }
}
