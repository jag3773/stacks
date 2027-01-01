//! « Join a vault »: the code another device shows, and the folder that receives the vault.

use std::path::{Path, PathBuf};

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::lang::tr;
use zeroize::Zeroizing;

use super::{Form, classical, field, number};
use crate::{
    ui::theme::Theme,
    views::{
        field::Field,
        library::{
            dialog::{Step, button, frame, label, labelled},
            parts::aside,
        },
        palette::{Confirm, Dismiss},
    },
};

pub enum GuestEvent {
    Join,
    /// A folder is to be chosen with the system's window.
    Choose,
    Cancel,
}

pub struct Guest {
    card: FocusHandle,
    code: Entity<Field>,
    name: Entity<Field>,
    pub folder: Option<PathBuf>,
    classical: bool,
    /// What the other screen must show too, once the code was used.
    pub number: Option<String>,
    pub step: Step,
    theme: Theme,
}

/// What was typed. Never printed: the code opens a bucket.
pub struct Typed {
    pub code: Zeroizing<String>,
    pub name: String,
    pub classical: bool,
}

impl EventEmitter<GuestEvent> for Guest {}

impl Focusable for Guest {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        match self.number {
            None => self.code.focus_handle(cx),
            Some(_) => self.card.clone(),
        }
    }
}

impl Guest {
    pub fn new(name: &str, t: Theme, cx: &mut Context<Self>) -> Guest {
        Guest {
            card: cx.focus_handle(),
            code: field("", true, t, cx),
            name: field(name, false, t, cx),
            folder: None,
            classical: false,
            number: None,
            step: Step::Idle,
            theme: t,
        }
    }

    pub fn typed(&self, cx: &gpui::App) -> Typed {
        Typed {
            code: Zeroizing::new(self.code.read(cx).text().to_string()),
            name: self.name.read(cx).text().trim().to_string(),
            classical: self.classical,
        }
    }

    pub fn set_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folder = Some(folder);
        self.changed(cx);
    }

    /// The code was used: it is good for nothing more.
    pub fn wait(&mut self, shown: String, cx: &mut Context<Self>) {
        self.number = Some(shown);
        self.code.update(cx, |code, cx| code.clear(cx));
        self.step = Step::Running(tr("Waiting for the other device…", "En attente de l'autre appareil…").into());
        cx.notify();
    }

    /// It did not work: the form is there again, with what was typed.
    pub fn failed(&mut self, why: String, cx: &mut Context<Self>) {
        (self.number, self.step) = (None, Step::Failed(why));
        cx.notify();
    }

    fn busy(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }

    fn form(&self, t: Theme, window: &Window, cx: &mut Context<Self>) -> gpui::Div {
        let flip = cx.listener(|this, _, _, cx| {
            if !this.busy() {
                this.classical = !this.classical;
                this.changed(cx);
            }
        });
        let why = tr(
            "On a device that is in the vault, choose \"Add a device…\": it shows a code, good once and for ten minutes.",
            "Sur un appareil qui est dans le coffre, choisissez « Ajouter un appareil… » : il affiche un code, qui sert une fois, pendant dix minutes.",
        );
        let kept = tr(
            "The folder may hold notes already. For a file that differs, the vault's version keeps the name, and yours is written beside it.",
            "Le dossier peut déjà contenir des notes. Pour un fichier différent, la version du coffre garde le nom, et la vôtre est écrite à côté.",
        );
        let folder = self.folder.as_deref().map(Path::display).map(|path| path.to_string());
        let chosen = folder.unwrap_or_else(|| tr("No folder chosen yet", "Aucun dossier choisi").into());
        let row = div()
            .flex()
            .items_center()
            .gap(t.px(10.))
            .child(div().debug_selector(|| "sync-folder".into()).flex_1().min_w_0().truncate().child(chosen))
            .child(button("sync-choose", tr("Choose…", "Choisir…"), false, self.busy(), t).on_click(cx.listener(
                |this, _, _, cx| {
                    if !this.busy() {
                        cx.emit(GuestEvent::Choose);
                    }
                },
            )));
        let folder = div()
            .flex()
            .flex_col()
            .gap(t.px(6.))
            .child(label(tr("Folder of the vault on this computer", "Dossier du coffre sur cet ordinateur"), t))
            .child(row)
            .child(aside(kept, t));
        let code = tr("Code of the other device", "Code de l'autre appareil");
        let name = tr("This device, as the others show it", "Cet appareil, tel que les autres l'affichent");
        div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(aside(why, t))
            .child(labelled("sync-code", code, "stacks1:…", &self.code, t, window, cx))
            .child(folder)
            .child(labelled("sync-name", name, "", &self.name, t, window, cx))
            .child(classical(self.classical, t, |knob| knob.on_click(flip)))
    }
}

impl Form for Guest {
    fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            self.step = Step::Idle;
            cx.notify();
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            cx.emit(GuestEvent::Join);
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(GuestEvent::Cancel);
    }
}

impl Render for Guest {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let body = match &self.number {
            None => self.form(t, window, cx),
            Some(shown) => div().flex().flex_col().gap(t.px(8.)).child(number(shown, t)).child(tr(
                "If the other device shows the same number, say yes there. If it shows another one, refuse, and close this.",
                "Si l'autre appareil affiche le même numéro, acceptez là-bas. S'il en affiche un autre, refusez, et fermez ceci.",
            )),
        };
        let busy = self.busy();
        let mut buttons = vec![
            button("dialog-cancel", tr("Cancel", "Annuler"), false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
        ];
        if self.number.is_none() {
            let join = button("dialog-confirm", tr("Join", "Rejoindre"), true, busy, t);
            buttons.push(join.on_click(cx.listener(|this, _, _, cx| this.confirm(cx))).into_any_element());
        }
        frame("sync-guest", tr("Join a vault", "Rejoindre un coffre"), body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
