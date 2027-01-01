//! The dialogs that start, set and end Stacks Sync in this folder: the bucket and its keys, the rules, leaving.

use ::sync::{SyncError, bucket::s3::Place};
use logic::sync::filter::Rules;
use replica::{
    settings::{KeysIn, Settings},
    setup::{self, Wish},
};
use zeroize::Zeroizing;

use super::{
    sync_turn::{Claim, Claimed},
    *,
};
use crate::views::{
    library::ask::Ask,
    library::dialog::{DialogEvent, Step},
    sync::{
        rules::{RulesEditor, RulesEvent},
        setup::SetUp,
    },
};

/// Where the app keeps the keys. Tests have no keychain.
pub(super) const KEYS: KeysIn = if cfg!(test) { KeysIn::File } else { KeysIn::Keychain };

/// What a new device starts with. A name left empty is this computer's.
pub(super) fn wish(root: &Path, name: String, classical: bool) -> Wish {
    let name = Some(name).filter(|name| !name.is_empty()).unwrap_or_else(git::host);
    Wish { root: root.to_path_buf(), name, rules: Rules::defaults(), classical, keys: KEYS }
}

/// Another set-up of the same folder is not over: two would make two vaults, and the last would hide the first.
pub(super) fn busy_folder() -> &'static str {
    tr(
        "This folder is being set up already: wait until it is done.",
        "Ce dossier est déjà en cours de configuration : attendez que ce soit terminé.",
    )
}

impl Shell {
    /// « Set up Stacks Sync… »: where the bucket is. A vault that is synced shows its settings.
    pub(super) fn set_up_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault.clone() else { return };
        if self.stacks.settings.is_some() || self.stacks.unread.is_some() {
            return self.open_settings(Some(settings_page::Section::Sync), window, cx);
        }
        // One that is under way goes on without its form.
        if self.say_claimed(cx) {
            return;
        }
        let theme = self.theme;
        let form = cx.new(|cx| SetUp::new(&git::host(), theme, cx));
        cx.subscribe_in(&form, window, move |this, form, event, window, cx| match event {
            DialogEvent::Confirm => this.create_stacks(&root, form, window, cx),
            DialogEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&form, window, cx);
    }

    fn create_stacks(&mut self, root: &Path, form: &Entity<SetUp>, window: &mut Window, cx: &mut Context<Self>) {
        let typed = form.read(cx).typed(cx);
        // A bucket in a folder (a network disk) has neither name nor keys.
        let folder = typed.address.starts_with(setup::FOLDER);
        let missing = match () {
            _ if typed.address.is_empty() => Some(tr("Give the bucket's address.", "Indiquez l'adresse du bucket.")),
            _ if folder => None,
            _ if typed.bucket.is_empty() => Some(tr("Give the bucket's name.", "Indiquez le nom du bucket.")),
            _ if typed.access.is_empty() || typed.secret.is_empty() => {
                Some(tr("Give the two keys.", "Indiquez les deux clés."))
            }
            _ => None,
        };
        let claimed = missing.is_none().then(|| Claimed::new(root, Claim::SettingUp)).flatten();
        let missing = missing.or_else(|| claimed.is_none().then(busy_folder));
        let step = match missing {
            Some(why) => Step::Failed(why.into()),
            None => Step::Running(tr("Trying the bucket…", "Essai du bucket…").into()),
        };
        form.update(cx, |form, cx| {
            form.step = step;
            cx.notify();
        });
        if missing.is_some() {
            return;
        }
        self.flush(cx);
        let wish = wish(root, typed.name, typed.classical);
        let place = Place { endpoint: typed.address, bucket: typed.bucket, region: typed.region };
        let (access, secret): (Zeroizing<String>, Zeroizing<String>) = (typed.access, typed.secret);
        let form = form.downgrade();
        cx.spawn_in(window, async move |this, cx| {
            let create = async move { setup::create(&wish, place, &access, &secret) };
            let made = cx.background_executor().spawn(create).await;
            drop(claimed);
            this.update_in(cx, |this, window, cx| {
                let shown = form.upgrade().filter(|form| this.shows_dialog(form.entity_id()));
                match (made, shown) {
                    (Ok(made), shown) => {
                        // The form goes, and the keys typed in it with it.
                        if shown.is_some() {
                            this.close_dialog(window, cx);
                        }
                        this.begin_stacks(&made, window, cx);
                        this.say(
                            Tone::Done,
                            tr(
                                "Sync is set up. Your files are sent in the background: add a second device, or keep a backup",
                                "La synchronisation est configurée. Vos fichiers partent en arrière-plan : ajoutez un deuxième appareil, ou gardez une sauvegarde",
                            ),
                            cx,
                        );
                    }
                    (Err(e), Some(form)) => form.update(cx, |form, cx| {
                        form.step = Step::Failed(e.to_string());
                        cx.notify();
                    }),
                    (Err(e), None) => this.say_stopped(&e, cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// A folder was just set up or joined: if it is the open vault, its sync starts.
    pub(super) fn begin_stacks(&mut self, made: &Settings, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_synced_root(&made.root) {
            self.open_stacks(window, cx);
            self.read_devices(cx);
        }
    }

    /// The editor of this device's rules.
    pub(super) fn edit_stacks_rules(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.stacks.settings.clone() else { return };
        let (theme, rules) = (self.theme, settings.rules.clone());
        let warn = move |rules| replica::settings::Settings { rules, ..settings.clone() }.warning();
        let editor = cx.new(|cx| RulesEditor::new(&rules, warn, theme, window, cx));
        cx.subscribe_in(&editor, window, |this, editor, event, window, cx| {
            let done = match event {
                RulesEvent::Apply(lines) => this.set_stacks_rules(lines.clone(), window, cx),
                RulesEvent::Leave => Ok(()),
            };
            match done {
                Ok(()) => this.close_dialog(window, cx),
                Err(why) => editor.update(cx, |editor, cx| editor.refused(why, cx)),
            }
            cx.notify();
        })
        .detach();
        self.show_dialog(&editor, window, cx);
    }

    /// Asks before this folder stops being synced.
    pub(super) fn ask_leave_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stacks.settings.is_none() || self.say_claimed(cx) {
            return;
        }
        let lines = [
            tr(
                "Your files stay here, in the bucket, and on your other devices. What you change from now on stays on this computer.",
                "Vos fichiers restent ici, dans le bucket, et sur vos autres appareils. Ce que vous modifierez désormais restera sur cet ordinateur.",
            ),
            tr(
                "This computer forgets the vault's key. If it is the only device, nobody can open what is in the bucket any more.",
                "Cet ordinateur oublie la clé du coffre. S'il est le seul appareil, personne ne pourra plus ouvrir ce qui est dans le bucket.",
            ),
        ];
        let title = tr("Stop syncing this folder?", "Ne plus synchroniser ce dossier ?");
        let act = |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            this.close_dialog(window, cx);
            this.leave_stacks(window, cx);
        };
        let view = self.question(title, &lines, tr("Stop syncing", "Ne plus synchroniser"), act, window, cx);
        view.update(cx, |ask, _| ask.risky = true);
    }

    /// Asks before a device is taken off the vault.
    pub(super) fn ask_take_off(&mut self, device: ::sync::Member, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.stacks.devices.as_deref().unwrap_or_default();
        let name = logic::lang::quoted(sync_state::device_label(&device, all));
        let title = logic::lang::colon(tr("Take off the vault", "Retirer du coffre"), name);
        let web = self.has_access();
        let lines = [
            tr(
                "The vault's key is changed: the device reads nothing written after that. It keeps what it had.",
                "La clé du coffre est changée : l'appareil ne lit plus rien de ce qui est écrit ensuite. Il garde ce qu'il avait.",
            ),
            tr(
                "Then change the access key: until the old one is deleted at your storage provider, the device could still delete objects in the bucket. It is the key of this computer too, if the device joined with a code made here.",
                "Changez ensuite la clé d'accès : tant que l'ancienne n'est pas supprimée chez votre fournisseur de stockage, l'appareil pourrait encore effacer des objets du bucket. C'est aussi la clé de cet ordinateur, si l'appareil est entré avec un code fait ici.",
            ),
            tr(
                "Make a new one there, give it to each device that stays with \"Change the access key…\", and only then delete the old one.",
                "Créez-en une nouvelle là-bas, donnez-la à chaque appareil qui reste avec « Changer la clé d'accès… », et supprimez l'ancienne seulement après.",
            ),
        ];
        // A bucket in a folder has no key to change.
        let lines = if web { &lines[..] } else { &lines[..1] };
        let id = device.id;
        let act = move |this: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            let asked = this.dialog_of::<Ask>().map(|ask| ask.entity_id());
            this.answer_step(
                Step::Running(tr("Changing the vault's key…", "Changement de la clé du coffre…").into()),
                cx,
            );
            cx.spawn_in(window, async move |this, cx| {
                let done: Result<(), SyncError> = match sync_hand::Hand::take(&this, cx).await {
                    Ok(hand) => {
                        let revoke = move |engine: &mut ::sync::engine::Engine| {
                            futures::executor::block_on(engine.revoke(id))
                        };
                        hand.ask(&this, cx, revoke).await
                    }
                    Err(e) => Err(e),
                };
                this.update_in(cx, |this, window, cx| {
                    let fine = done.is_ok();
                    // It may have been closed meanwhile, for another.
                    match asked.is_some_and(|id| this.shows_dialog(id)) {
                        true => this.end_question(done, window, cx),
                        false => done.err().into_iter().for_each(|e| this.say(Tone::Failed, e.to_string(), cx)),
                    }
                    if fine {
                        let said = match web {
                            true => tr(
                                "The device is taken off. Now change the access key on the devices that stay, then delete the old one",
                                "L'appareil est retiré. Changez maintenant la clé d'accès sur les appareils qui restent, puis supprimez l'ancienne",
                            ),
                            false => tr("The device is taken off", "L'appareil est retiré"),
                        };
                        this.say(Tone::Done, said, cx);
                        this.read_devices(cx);
                    }
                })
                .ok();
            })
            .detach();
        };
        let view = self.question(&title, lines, tr("Take it off", "Le retirer"), act, window, cx);
        view.update(cx, |ask, _| ask.risky = true);
    }
}
