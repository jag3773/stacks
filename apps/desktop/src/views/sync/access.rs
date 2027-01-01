//! « Change the access key »: the new keys of the bucket, for a vault that is synced already.

use gpui::{Context, Entity, EventEmitter, FocusHandle, Focusable, Window, div, prelude::*};
use logic::lang::tr;
use zeroize::Zeroizing;

use super::{Form, classical, field};
use crate::{
    ui::theme::Theme,
    views::{
        field::Field,
        library::{
            dialog::{DialogEvent, Step, button, frame, labelled},
            parts::aside,
        },
        palette::{Confirm, Dismiss},
    },
};

pub struct Access {
    card: FocusHandle,
    access: Entity<Field>,
    secret: Entity<Field>,
    classical: bool,
    pub step: Step,
    theme: Theme,
}

/// What was typed. Never printed: it has the keys.
pub struct Typed {
    pub access: Zeroizing<String>,
    pub secret: Zeroizing<String>,
    pub classical: bool,
}

impl EventEmitter<DialogEvent> for Access {}

impl Focusable for Access {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.access.focus_handle(cx)
    }
}

impl Access {
    /// `classical`: what the vault accepts now.
    pub fn new(classical: bool, t: Theme, cx: &mut Context<Self>) -> Access {
        let (access, secret) = (field("", true, t, cx), field("", true, t, cx));
        Access { card: cx.focus_handle(), access, secret, classical, step: Step::Idle, theme: t }
    }

    pub fn typed(&self, cx: &gpui::App) -> Typed {
        let text = |field: &Entity<Field>| Zeroizing::new(field.read(cx).text().trim().to_string());
        Typed { access: text(&self.access), secret: text(&self.secret), classical: self.classical }
    }

    fn busy(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }
}

impl Form for Access {
    fn changed(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            self.step = Step::Idle;
            cx.notify();
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if !self.busy() {
            cx.emit(DialogEvent::Confirm);
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        cx.emit(DialogEvent::Cancel);
    }
}

impl Render for Access {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let flip = cx.listener(|this, _, _, cx| {
            if !this.busy() {
                this.classical = !this.classical;
                this.changed(cx);
            }
        });
        let why = tr(
            "Make a new key at your storage provider, for the same bucket, and give it here. Do the same on each device that stays. Delete the old key last: a device that still has it stops syncing then.",
            "Créez une nouvelle clé chez votre fournisseur de stockage, pour le même bucket, et donnez-la ici. Faites de même sur chaque appareil qui reste. Supprimez l'ancienne clé en dernier : un appareil qui l'a encore ne se synchronise plus ensuite.",
        );
        let kept = tr(
            "Left empty, the keys stay as they are. Nothing changes if the vault is not found with the new ones.",
            "Laissées vides, les clés restent les mêmes. Rien ne change si le coffre n'est pas trouvé avec les nouvelles.",
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(aside(why, t))
            .child(labelled("sync-access", "Access Key ID", "", &self.access, t, window, cx))
            .child(labelled("sync-secret", "Secret Access Key", "", &self.secret, t, window, cx))
            .child(aside(kept, t))
            .child(classical(self.classical, t, |knob| knob.on_click(flip)));
        let busy = self.busy();
        let leave = if busy { tr("Close", "Fermer") } else { tr("Cancel", "Annuler") };
        let buttons = vec![
            button("dialog-cancel", leave, false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-confirm", tr("Change it", "La changer"), true, busy, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        let title = tr("Change the access key", "Changer la clé d'accès");
        frame("sync-access-key", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
