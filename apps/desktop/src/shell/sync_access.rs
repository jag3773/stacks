//! Another access key for the bucket of this vault: after a device was lost, or when the provider refuses the old one.

use ::sync::SyncError;
use replica::{settings::Settings, setup};

use super::{
    sync_turn::{Claim, Claimed, Turn},
    *,
};
use crate::views::{
    library::dialog::{DialogEvent, Step},
    sync::access::Access,
};

/// What the button and the line of the list say.
pub(super) fn change() -> &'static str {
    tr("Change the access key…", "Changer la clé d'accès…")
}

impl Shell {
    /// The bucket is at a provider: one in a folder has no key.
    pub(super) fn has_access(&self) -> bool {
        self.stacks.settings.as_ref().is_some_and(|settings| !settings.place.endpoint.starts_with(setup::FOLDER))
    }

    pub(super) fn change_access(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(classical) = self.stacks.settings.as_ref().map(|settings| settings.classical) else { return };
        if self.say_claimed(cx) {
            return;
        }
        let theme = self.theme;
        let form = cx.new(|cx| Access::new(classical, theme, cx));
        cx.subscribe_in(&form, window, |this, form, event, window, cx| match event {
            DialogEvent::Confirm => this.reconnect_stacks(form, window, cx),
            DialogEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&form, window, cx);
    }

    /// Sync stops, the vault is looked for with the new keys, and sync starts again: with them, or as it was.
    fn reconnect_stacks(&mut self, form: &Entity<Access>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.stacks.settings.as_ref() else { return };
        let (root, typed) = (settings.root.clone(), form.read(cx).typed(cx));
        let (empty, half) = match (typed.access.is_empty(), typed.secret.is_empty()) {
            (true, true) => (true, false),
            (access, secret) => (false, access || secret),
        };
        let claimed = match half || empty && typed.classical == settings.classical {
            true => Err(tr("Give the two keys.", "Indiquez les deux clés.")),
            false => Claimed::new(&root, Claim::Rekeying).ok_or_else(sync_setup::busy_folder),
        };
        let step = match &claimed {
            Ok(_) => Step::Running(tr("Trying the bucket…", "Essai du bucket…").into()),
            Err(why) => Step::Failed((*why).into()),
        };
        form.update(cx, |form, cx| {
            form.step = step;
            cx.notify();
        });
        let Ok(claimed) = claimed else { return };
        self.stop_stacks();
        let form = form.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let turn = Turn::wait(&root, cx).await;
            let at = root.clone();
            let change = async move {
                let _turn = turn;
                let settings = Settings::load(&at)?.ok_or(SyncError::Stopped)?;
                let access = (!empty).then(|| (typed.access.to_string(), typed.secret.to_string()));
                setup::reconnect(&settings, None, access, typed.classical)
            };
            let done = cx.background_executor().spawn(change).await;
            drop(claimed);
            this.update_in(cx, |this, window, cx| {
                if this.is_synced_root(&root) {
                    this.open_stacks(window, cx);
                    this.read_devices(cx);
                }
                let shown = form.upgrade().filter(|form| this.shows_dialog(form.entity_id()));
                match (done, shown) {
                    (Ok(_), shown) => {
                        // The form goes, and the keys typed in it with it.
                        if shown.is_some() {
                            this.close_dialog(window, cx);
                        }
                        let said = tr(
                            "The vault opens with these settings. Do the same on your other devices",
                            "Le coffre s'ouvre avec ces réglages. Faites de même sur vos autres appareils",
                        );
                        this.say(Tone::Done, said, cx);
                    }
                    (Err(e), Some(form)) => form.update(cx, |form, cx| {
                        form.step = Step::Failed(e.to_string());
                        cx.notify();
                    }),
                    (Err(e), None) => this.say(Tone::Failed, e.to_string(), cx),
                }
            })
            .ok();
        })
        .detach();
    }
}
