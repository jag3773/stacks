//! « Add a device »: the code to give it, then its name and the number to compare. Enter never lets a device in.

use std::rc::Rc;

use gpui::{ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::lang::{quoted, tr};
use zeroize::Zeroizing;

use super::number;
use crate::{
    ui::{
        qr::{self, Squares},
        theme::Theme,
    },
    views::{
        library::{
            dialog::{Step, button, frame},
            parts::aside,
        },
        palette::Dismiss,
    },
};

/// The side of the picture of the code, in which one square is two to three pixels.
const PICTURE: f32 = 260.;

pub enum HostEvent {
    /// The number is the same on both screens.
    Admit,
    /// It is not, or nobody asked for this.
    Refuse,
    /// Another code: this one was used, or is too old.
    Again,
    Cancel,
}

pub struct Host {
    card: FocusHandle,
    code: Option<Zeroizing<String>>,
    picture: Option<Rc<Squares>>,
    /// What was put on the clipboard: taken back once the code is of no more use.
    copied: Option<Zeroizing<String>>,
    /// Whole minutes the code is still good for.
    left: i64,
    /// Who asks, and the number of its screen.
    guest: Option<(String, String)>,
    pub step: Step,
    theme: Theme,
}

impl EventEmitter<HostEvent> for Host {}

impl Focusable for Host {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.card.clone()
    }
}

impl Host {
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Host {
        let step = Step::Loading(tr("Making a code…", "Création d'un code…").into());
        let card = cx.focus_handle();
        cx.on_release(|this, cx| this.take_back(cx)).detach();
        Host { card, code: None, picture: None, copied: None, left: 0, guest: None, step, theme }
    }

    pub fn show(&mut self, code: Zeroizing<String>, left: i64, cx: &mut Context<Self>) {
        self.picture = qr::squares(&code).map(Rc::new);
        (self.code, self.left) = (Some(code), left);
        self.step = Step::Loading(tr("Waiting for the other device…", "En attente de l'autre appareil…").into());
        cx.notify();
    }

    /// The code opens the bucket for as long as the access key in it does: it is not left on the clipboard. What was
    /// copied since stays.
    // ponytail: a program that keeps the history of the clipboard has it all the same. The guide says so.
    fn take_back(&mut self, cx: &mut gpui::App) {
        let Some(code) = self.copied.take() else { return };
        if cx.read_from_clipboard().and_then(|item| item.text()).is_some_and(|text| text == *code) {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    }

    pub fn set_left(&mut self, left: i64, cx: &mut Context<Self>) {
        if self.left != left {
            self.left = left;
            cx.notify();
        }
    }

    /// A device used the code: it is good for nothing more, and no longer shown.
    pub fn ask(&mut self, name: String, number: String, cx: &mut Context<Self>) {
        (self.code, self.picture) = (None, None);
        self.take_back(cx);
        (self.guest, self.step) = (Some((name, number)), Step::Ready);
        cx.notify();
    }

    pub fn failed(&mut self, why: String, cx: &mut Context<Self>) {
        (self.code, self.picture, self.guest) = (None, None, None);
        self.take_back(cx);
        self.step = Step::Failed(why);
        cx.notify();
    }

    fn render_code(&self, code: &str, t: Theme, cx: &mut Context<Self>) -> gpui::Div {
        let why = tr(
            "On the other device, choose \"Join a vault…\" and paste this code. Give it to nobody else: it holds your access key, which opens the bucket even once the code is too old.",
            "Sur l'autre appareil, choisissez « Rejoindre un coffre… » et collez ce code. Ne le donnez à personne d'autre : il contient votre clé d'accès, qui ouvre le bucket même quand le code est périmé.",
        );
        let left = match self.left {
            ..=0 => tr("Good for less than a minute.", "Valable moins d'une minute.").to_string(),
            left => format!("{} {left} min.", tr("Good once, for", "Sert une fois, pendant")),
        };
        let said = if self.copied.is_some() { tr("Copied", "Copié") } else { tr("Copy the code", "Copier le code") };
        let copy = button("sync-copy", said, true, false, t).on_click(cx.listener(|this, _, _, cx| {
            if let Some(code) = &this.code {
                cx.write_to_clipboard(ClipboardItem::new_string(code.to_string()));
                this.copied = Some(code.clone());
                cx.notify();
            }
        }));
        let text = div()
            .id("sync-code-text")
            .debug_selector(|| "sync-code-text".into())
            .max_h(t.px(54.))
            .overflow_y_scroll()
            .p(t.px(8.))
            .rounded(t.small())
            .bg(t.code_bg)
            .font_family(t.mono)
            .text_size(t.font_small())
            .child(code.to_string());
        let picture = self.picture.clone().map(|code| {
            div().debug_selector(|| "sync-qr".into()).flex().justify_center().child(qr::draw(code, PICTURE, t))
        });
        let line = div().flex().items_center().gap(t.px(12.)).child(copy).child(aside(left, t));
        div().flex().flex_col().gap(t.px(12.)).child(why).children(picture).child(text).child(line)
    }
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let body = match (&self.code, &self.guest) {
            (Some(code), _) => self.render_code(&code.clone(), t, cx),
            (None, Some((name, shown))) => div()
                .flex()
                .flex_col()
                .gap(t.px(8.))
                .child(div().debug_selector(|| "sync-guest-name".into()).child(format!(
                    "{} {}",
                    quoted(name),
                    tr(
                        "asks to join this vault. Its screen must show:",
                        "demande à rejoindre ce coffre. Son écran doit afficher :"
                    )
                )))
                .child(number(shown, t))
                .child(tr(
                    "Say yes only if the other screen shows this number. The device will read and change every note.",
                    "N'acceptez que si l'autre écran affiche ce numéro. L'appareil pourra lire et modifier toutes les notes.",
                )),
            (None, None) => div(),
        };
        let busy = matches!(self.step, Step::Running(_));
        let cancel = button("dialog-cancel", tr("Close", "Fermer"), false, false, t)
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HostEvent::Cancel)));
        let mut buttons = Vec::new();
        if self.guest.is_some() && !busy {
            let no = button("sync-refuse", tr("No", "Non"), true, false, t);
            let yes =
                button("sync-admit", tr("Yes, it is the same number", "Oui, c'est le même numéro"), false, false, t);
            buttons.push(no.on_click(cx.listener(|_, _, _, cx| cx.emit(HostEvent::Refuse))).into_any_element());
            buttons.push(yes.on_click(cx.listener(|_, _, _, cx| cx.emit(HostEvent::Admit))).into_any_element());
        } else {
            buttons.push(cancel.into_any_element());
        }
        if matches!(self.step, Step::Failed(_)) {
            let again = button("sync-again", tr("Make another code", "Faire un autre code"), true, false, t);
            buttons.push(again.on_click(cx.listener(|_, _, _, cx| cx.emit(HostEvent::Again))).into_any_element());
        }
        frame("sync-host", tr("Add a device", "Ajouter un appareil"), body, &self.step, buttons, &self.card, t)
            // Escape on the question is a refusal: what was asked must not stay open.
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                // After the yes there is nothing left to refuse.
                let asked = this.guest.is_some() && !matches!(this.step, Step::Running(_));
                cx.emit(if asked { HostEvent::Refuse } else { HostEvent::Cancel })
            }))
    }
}
