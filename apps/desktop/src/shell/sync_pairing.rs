//! A device joins the vault, seen from both sides: the one that shows a code and says yes, and the one that uses it.

use ::sync::{
    SyncError,
    pairing::{GOOD_MS, Guest as Asking, Invitation},
};
use futures::executor::block_on;
use replica::{SystemClock, setup};
use zeroize::Zeroizing;

use super::{
    sync_hand::Hand,
    sync_setup::{busy_folder, wish},
    sync_turn::{Claim, Claimed},
    *,
};
use crate::views::{
    library::dialog::Step,
    sync::{
        guest::{Guest, GuestEvent},
        host::{Host, HostEvent},
    },
};

/// How often each side asks the bucket whether the other one answered.
const EACH: Duration = Duration::from_millis(1500);

/// The side that invites, once a code is made.
#[derive(Clone)]
struct Inviting {
    hand: Hand,
    invitation: Arc<Invitation>,
    guest: Option<Asking>,
}

type Invited = std::rc::Rc<std::cell::RefCell<Option<Inviting>>>;

impl Shell {
    /// « Add a device… »: shows a code, then asks whether the number of the device that used it is the same.
    pub(super) fn add_device(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stacks.settings.is_none() {
            return self.set_up_stacks(window, cx);
        }
        let theme = self.theme;
        let view = cx.new(|cx| Host::new(theme, cx));
        let invited = Invited::default();
        let kept = invited.clone();
        cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            HostEvent::Admit => this.admit_device(view, &kept, window, cx),
            HostEvent::Refuse => {
                this.close_dialog(window, cx);
                // The code has the keys of the bucket in it, and no provider knows that it is over.
                let said = match this.has_access() {
                    true => tr(
                        "The device was not let in. If you do not know it, change the access key (Settings, Sync & backup): the code it used still opens the bucket",
                        "L'appareil n'a pas été accepté. Si vous ne le connaissez pas, changez la clé d'accès (Réglages, Synchro et sauvegarde) : le code qu'il a utilisé ouvre encore le bucket",
                    ),
                    false => tr("The device was not let in", "L'appareil n'a pas été accepté"),
                };
                this.say(Tone::Info, said, cx);
            }
            HostEvent::Again => this.add_device(window, cx),
            HostEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&view, window, cx);
        let id = view.entity_id();
        cx.spawn_in(window, async move |this, cx| {
            let done = invite(&this, &view, invited, cx).await;
            if let Err(e) = done {
                this.update(cx, |this, cx| {
                    if this.shows_dialog(id) {
                        view.update(cx, |view, cx| view.failed(e.to_string(), cx));
                    }
                })
                .ok();
            }
        })
        .detach();
    }

    fn admit_device(&mut self, view: &Entity<Host>, invited: &Invited, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Inviting { hand, invitation, guest: Some(guest) }) = invited.borrow().clone() else { return };
        let running = Step::Running(tr("Giving it the vault's key…", "Envoi de la clé du coffre…").into());
        view.update(cx, |view, cx| {
            view.step = running;
            cx.notify();
        });
        let view = view.clone();
        cx.spawn_in(window, async move |this, cx| {
            let admit = move |engine: &mut ::sync::engine::Engine| block_on(engine.admit(&invitation, &guest));
            let done = hand.ask(&this, cx, admit).await;
            this.update_in(cx, |this, window, cx| {
                let shown = this.shows_dialog(view.entity_id());
                match done {
                    Ok(()) => {
                        if shown {
                            this.close_dialog(window, cx);
                        }
                        this.say(Tone::Done, tr("The device is in", "L'appareil est accepté"), cx);
                        this.read_devices(cx);
                    }
                    Err(e) if shown => view.update(cx, |view, cx| view.failed(e.to_string(), cx)),
                    Err(e) => this.say(Tone::Failed, e.to_string(), cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// « Join a vault… »: the code of another device, and a folder. Also without a vault open.
    pub(super) fn join_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let form = cx.new(|cx| Guest::new(&git::host(), theme, cx));
        cx.subscribe_in(&form, window, |this, form, event, window, cx| match event {
            GuestEvent::Join => this.use_code(form, window, cx),
            GuestEvent::Choose => choose_folder(form.clone(), window, cx),
            GuestEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(&form, window, cx);
    }

    fn use_code(&mut self, form: &Entity<Guest>, window: &mut Window, cx: &mut Context<Self>) {
        let (typed, folder) = (form.read(cx).typed(cx), form.read(cx).folder.clone());
        let Some(folder) = folder.filter(|_| !typed.code.trim().is_empty()) else {
            let why = match typed.code.trim().is_empty() {
                true => tr("Paste the code of the other device.", "Collez le code de l'autre appareil."),
                false => {
                    tr("Choose the folder that receives the vault.", "Choisissez le dossier qui reçoit le coffre.")
                }
            };
            return form.update(cx, |form, cx| form.failed(why.into(), cx));
        };
        let Some(claimed) = Claimed::new(&folder, Claim::SettingUp) else {
            return form.update(cx, |form, cx| form.failed(busy_folder().into(), cx));
        };
        self.flush(cx);
        form.update(cx, |form, cx| {
            form.step = Step::Running(tr("Asking to join…", "Demande en cours…").into());
            cx.notify();
        });
        let form = form.clone();
        cx.spawn_in(window, async move |this, cx| {
            let wish = wish(&folder, typed.name, typed.classical);
            let code = typed.code;
            let joined = async {
                let ask = async move { setup::join(wish, &code, None) };
                let waiting = Arc::new(cx.background_executor().spawn(ask).await?);
                let shown = |this: &Shell| this.shows_dialog(form.entity_id());
                if !this.read_with(cx, |this, _| shown(this)).unwrap_or(false) {
                    return Ok(None);
                }
                // First the number, once the other device saw this one; then the keys, once its user said yes.
                let mut numbered = false;
                loop {
                    let asked = waiting.clone();
                    let answer = cx.background_executor().spawn(async move {
                        if numbered { asked.granted().map(Answer::In) } else { asked.number().map(Answer::Number) }
                    });
                    match answer.await {
                        Ok(Answer::In(Some(made))) => return Ok(Some(made)),
                        Ok(Answer::Number(Some(number))) => {
                            numbered = true;
                            form.update(cx, |form, cx| form.wait(number, cx));
                        }
                        Ok(_) => {}
                        // The network went for a moment: the other device may have said yes already.
                        Err(SyncError::Bucket(e)) if e.passes() => {}
                        Err(e) => return Err(e),
                    }
                    cx.background_executor().timer(EACH).await;
                    // Closed: nothing more is asked, and the vault is not joined.
                    if !this.read_with(cx, |this, _| shown(this)).unwrap_or(false) {
                        return Ok(None);
                    }
                }
            }
            .await;
            drop(claimed);
            this.update_in(cx, |this, window, cx| {
                let shown = this.shows_dialog(form.entity_id());
                match joined {
                    Ok(None) => {}
                    Ok(Some(made)) => {
                        if shown {
                            this.close_dialog(window, cx);
                        }
                        this.begin_stacks(&made, window, cx);
                        if !this.is_synced_root(&made.root) {
                            this.switch_to(folder.clone(), window, cx);
                        }
                        let said = tr("This device is in the vault", "Cet appareil est dans le coffre");
                        if this.is_synced_root(&made.root) {
                            return this.say(Tone::Done, said, cx);
                        }
                        // The switch was refused (git at work, a note that cannot be saved): nothing is synced until
                        // it is opened, and the list of vaults has it.
                        this.remember_vault(&folder);
                        let open = tr(
                            "open it with \"Switch vault\" to sync it",
                            "ouvrez-le par « Changer de coffre » pour le synchroniser",
                        );
                        this.say(Tone::Info, logic::lang::colon(format!("{said}, {}", folder.display()), open), cx);
                    }
                    Err(e) if shown => form.update(cx, |form, cx| form.failed(e.to_string(), cx)),
                    Err(e) => this.say(Tone::Failed, e.to_string(), cx),
                }
            })
            .ok();
        })
        .detach();
    }
}

/// What a device that asked to join is told.
enum Answer {
    Number(Option<String>),
    In(Option<replica::settings::Settings>),
}

/// Makes a code, shows it, and waits for the device that uses it. Ends when the dialog is closed.
async fn invite(
    this: &gpui::WeakEntity<Shell>,
    view: &Entity<Host>,
    invited: Invited,
    cx: &mut gpui::AsyncApp,
) -> Result<(), SyncError> {
    let gone = || SyncError::Stopped;
    let hand = Hand::take(this, cx).await?;
    let place = this.read_with(cx, |this, _| this.stacks.settings.as_ref().map(|settings| settings.place.clone()));
    let place = place.ok().flatten().ok_or_else(gone)?;
    let make = move |engine: &mut ::sync::engine::Engine| {
        let invitation = engine.invite(place, None)?;
        let code = Zeroizing::new(invitation.to_text()?);
        Ok((invitation, code))
    };
    let (invitation, code) = hand.ask(this, cx, make).await?;
    let (invitation, started) = (Arc::new(invitation), Instant::now());
    let left = move || (GOOD_MS / 1000 - started.elapsed().as_secs() as i64).max(0) / 60;
    *invited.borrow_mut() = Some(Inviting { hand: hand.clone(), invitation: invitation.clone(), guest: None });
    view.update(cx, |view, cx| view.show(code, left(), cx));
    loop {
        let shown = this.read_with(cx, |this, _| this.shows_dialog(view.entity_id()));
        if !shown.unwrap_or(false) {
            return Ok(());
        }
        let asked = invitation.clone();
        let look = move |engine: &mut ::sync::engine::Engine| block_on(engine.asked(&asked));
        match hand.ask(this, cx, look).await {
            Ok(Some(guest)) => {
                let (name, number) = (sync_state::device_name(&guest.name), guest.number.clone());
                if let Some(inviting) = invited.borrow_mut().as_mut() {
                    inviting.guest = Some(guest);
                }
                view.update(cx, |view, cx| view.ask(name, number, cx));
                return Ok(());
            }
            Ok(None) => {}
            Err(SyncError::Bucket(e)) if e.passes() && !invitation.is_over(&SystemClock) => {}
            Err(e) => return Err(e),
        }
        view.update(cx, |view, cx| view.set_left(left(), cx));
        cx.background_executor().timer(EACH).await;
    }
}

fn choose_folder(form: Entity<Guest>, window: &mut Window, cx: &mut Context<Shell>) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some(tr("Put the vault here", "Mettre le coffre ici").into()),
    });
    cx.spawn_in(window, async move |_, cx| {
        if let Ok(Ok(Some(paths))) = paths.await
            && let Some(folder) = paths.into_iter().next()
        {
            form.update(cx, |form, cx| form.set_folder(folder, cx));
        }
    })
    .detach();
}
