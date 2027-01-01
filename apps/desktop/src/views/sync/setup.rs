//! « Set up Stacks Sync »: where the bucket is, and the keys that open it.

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

pub struct SetUp {
    card: FocusHandle,
    address: Entity<Field>,
    bucket: Entity<Field>,
    region: Entity<Field>,
    access: Entity<Field>,
    secret: Entity<Field>,
    name: Entity<Field>,
    classical: bool,
    pub step: Step,
    theme: Theme,
}

/// What was typed. Never printed: it has the keys.
pub struct Typed {
    pub address: String,
    pub bucket: String,
    pub region: String,
    pub access: Zeroizing<String>,
    pub secret: Zeroizing<String>,
    pub name: String,
    pub classical: bool,
}

impl EventEmitter<DialogEvent> for SetUp {}

impl Focusable for SetUp {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.address.focus_handle(cx)
    }
}

impl SetUp {
    /// `name`: what this computer is called.
    pub fn new(name: &str, t: Theme, cx: &mut Context<Self>) -> SetUp {
        SetUp {
            card: cx.focus_handle(),
            address: field("", false, t, cx),
            bucket: field("", false, t, cx),
            region: field("auto", false, t, cx),
            access: field("", true, t, cx),
            secret: field("", true, t, cx),
            name: field(name, false, t, cx),
            classical: false,
            step: Step::Idle,
            theme: t,
        }
    }

    pub fn typed(&self, cx: &gpui::App) -> Typed {
        let text = |field: &Entity<Field>| field.read(cx).text().trim().to_string();
        Typed {
            address: text(&self.address),
            bucket: text(&self.bucket),
            region: Some(text(&self.region)).filter(|r| !r.is_empty()).unwrap_or_else(|| "auto".into()),
            access: Zeroizing::new(text(&self.access)),
            secret: Zeroizing::new(text(&self.secret)),
            name: text(&self.name),
            classical: self.classical,
        }
    }

    fn busy(&self) -> bool {
        matches!(self.step, Step::Running(_))
    }
}

impl Form for SetUp {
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

impl Render for SetUp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let flip = cx.listener(|this, _, _, cx| {
            if !this.busy() {
                this.classical = !this.classical;
                this.changed(cx);
            }
        });
        let why = tr(
            "Your devices meet in a bucket: a space at a storage provider such as Cloudflare R2. Everything is encrypted before it leaves this computer. If you lose every device, nobody can open what is in it: keep two devices, or a backup.",
            "Vos appareils se retrouvent dans un bucket : un espace chez un fournisseur de stockage comme Cloudflare R2. Tout est chiffré avant de quitter cet ordinateur. Si vous perdez tous vos appareils, personne ne peut ouvrir ce qu'il contient : gardez deux appareils, ou une sauvegarde.",
        );
        let keys = tr(
            "The keys go to this computer's keychain, never in a file of the vault.",
            "Les clés vont dans le trousseau de cet ordinateur, jamais dans un fichier du coffre.",
        );
        let address = tr("Address for S3 clients", "Adresse pour les clients S3");
        let hint = "https://<account>.r2.cloudflarestorage.com";
        let body = div()
            .flex()
            .flex_col()
            .gap(t.px(14.))
            .child(aside(why, t))
            .child(labelled("sync-address", address, hint, &self.address, t, window, cx))
            .child(labelled("sync-bucket", tr("Bucket's name", "Nom du bucket"), "", &self.bucket, t, window, cx))
            .child(labelled("sync-region", tr("Region", "Région"), "auto", &self.region, t, window, cx))
            .child(labelled("sync-access", "Access Key ID", "", &self.access, t, window, cx))
            .child(labelled("sync-secret", "Secret Access Key", "", &self.secret, t, window, cx))
            .child(aside(keys, t))
            .child(labelled(
                "sync-name",
                tr("This device, as the others show it", "Cet appareil, tel que les autres l'affichent"),
                "",
                &self.name,
                t,
                window,
                cx,
            ))
            .child(classical(self.classical, t, |knob| knob.on_click(flip)));
        let busy = self.busy();
        let leave = if busy { tr("Close", "Fermer") } else { tr("Cancel", "Annuler") };
        let buttons = vec![
            button("dialog-cancel", leave, false, false, t)
                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
                .into_any_element(),
            button("dialog-confirm", tr("Start syncing", "Commencer la synchronisation"), true, busy, t)
                .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)))
                .into_any_element(),
        ];
        let title = tr("Set up Stacks Sync", "Configurer Stacks Sync");
        frame("sync-setup", title, body, &self.step, buttons, &self.card, t)
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.cancel(cx)))
    }
}
