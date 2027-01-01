//! The engine of Stacks Sync, held from the window: started and dropped on other threads, and asked about the devices.

use std::sync::{Mutex, PoisonError};

use ::sync::{Member, SyncError, engine::Engine};
use futures::channel::oneshot;
use platform::signal::Signal;
use replica::{
    live::{Live, Status},
    settings::Settings,
    setup,
};

use super::{
    sync_turn::{Claim, Claimed, Turn, real},
    *,
};

/// How often an answer of the sync thread is looked for.
const ASK: Duration = Duration::from_millis(100);

/// Dropping `Live` waits for its thread: here another thread waits, wherever this is dropped.
pub(super) struct Running(Option<(Live, Turn)>);

impl Running {
    /// With the settings as they are written now: they may have changed while another program had the folder.
    pub(super) fn start(root: &Path, turn: Turn, signal: Arc<Signal>) -> Result<(Running, Settings), SyncError> {
        let settings = Settings::load(root)?.ok_or(SyncError::Stopped)?;
        let tell = move |_: &Status| {
            if !cfg!(test) {
                signal.raise();
            }
        };
        Ok((Running(Some((Live::start(&settings, tell)?, turn))), settings))
    }

    pub(super) fn live(&self) -> Option<&Live> {
        self.0.as_ref().map(|(live, _)| live)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some((live, turn)) = self.0.take() {
            // The process may end first: what sync does can be cut short at any moment.
            std::thread::spawn(move || {
                drop(live);
                drop(turn);
            });
        }
    }
}

/// Waits for an answer of the sync thread; `None` if it ended.
// ponytail: looked for ten times a second while something is asked, rather than woken: tests forbid another thread to
// wake a task, and one way is simpler than two.
pub(super) async fn heard<T>(mut answer: oneshot::Receiver<T>, cx: &mut gpui::AsyncApp) -> Option<T> {
    loop {
        match answer.try_recv() {
            Ok(Some(value)) => return Some(value),
            Ok(None) => cx.background_executor().timer(ASK).await,
            Err(_) => return None,
        }
    }
}

/// Who answers about the devices: the sync that runs, or an engine beside it when it is off, held by another program,
/// or busy with files for long.
#[derive(Clone)]
pub(super) enum Hand {
    Live,
    Aside(Arc<Mutex<Engine>>),
}

impl Hand {
    pub(super) async fn take(this: &gpui::WeakEntity<Shell>, cx: &mut gpui::AsyncApp) -> Result<Hand, SyncError> {
        let known = this.read_with(cx, |this, _| (this.stacks.is_free(), this.stacks.settings.clone()));
        let Ok((free, Some(settings))) = known else { return Err(SyncError::Stopped) };
        if free {
            return Ok(Hand::Live);
        }
        let open = async move { setup::aside(&settings) };
        Ok(Hand::Aside(Arc::new(Mutex::new(cx.background_executor().spawn(open).await?))))
    }

    /// Runs `work` with the engine, off the interface's thread.
    pub(super) async fn ask<T: Send + 'static>(
        &self,
        this: &gpui::WeakEntity<Shell>,
        cx: &mut gpui::AsyncApp,
        work: impl FnOnce(&mut Engine) -> Result<T, SyncError> + Send + 'static,
    ) -> Result<T, SyncError> {
        match self {
            Hand::Live => {
                let asked = this.read_with(cx, |this, _| this.stacks.live().map(|live| live.with(work)));
                let Ok(Some(answer)) = asked else { return Err(SyncError::Stopped) };
                heard(answer, cx).await.unwrap_or(Err(SyncError::Stopped))
            }
            Hand::Aside(engine) => {
                let (engine, (answer, receive)) = (engine.clone(), oneshot::channel());
                // A thread of its own: with no network it waits for half a minute, and those of the window are few.
                std::thread::spawn(move || {
                    answer.send(work(&mut engine.lock().unwrap_or_else(PoisonError::into_inner))).ok();
                });
                heard(receive, cx).await.unwrap_or(Err(SyncError::Stopped))
            }
        }
    }
}

impl Shell {
    /// Reads who is in the vault, for the settings. Out of reach, what was known stays.
    pub(super) fn read_devices(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.stacks.settings.as_ref().map(|settings| settings.root.clone()) else { return };
        // One at a time: with no network, each would hold a thread for half a minute.
        if std::mem::replace(&mut self.stacks.reading, true) {
            self.stacks.read_again = true;
            return;
        }
        cx.spawn(async move |this, cx| {
            let devices = list(&this, cx).await;
            this.update(cx, |this, cx| {
                // Another vault may be open by now: it has its own devices.
                if this.stacks.settings.as_ref().is_none_or(|settings| settings.root != root) {
                    return;
                }
                this.stacks.reading = false;
                if let Ok(devices) = devices {
                    this.stacks.devices = Some(devices).filter(|devices| !devices.is_empty());
                    cx.notify();
                }
                if std::mem::take(&mut this.stacks.read_again) {
                    this.read_devices(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Stops syncing this folder on this computer, once what runs has ended.
    pub(super) fn leave_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.stacks.settings.clone() else { return };
        // The question may have been open for long.
        let Some(claimed) = Claimed::new(&settings.root, Claim::Leaving) else {
            self.say_claimed(cx);
            return;
        };
        // If the program ends before, it does not start again by itself.
        self.change_stacks(|settings| settings.on = false).ok();
        self.stop_stacks();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let root = settings.root.clone();
            let turn = Turn::wait(&root, cx).await;
            let leave = async move {
                let _turn = turn;
                setup::leave(&settings)
            };
            let done = cx.background_executor().spawn(leave).await;
            drop(claimed);
            this.update_in(cx, |this, window, cx| {
                if this.is_synced_root(&root) {
                    this.open_stacks(window, cx);
                }
                match done {
                    Ok(()) => this.say(
                        Tone::Done,
                        tr(
                            "This folder is not synced any more. Its files are here, and in the bucket.",
                            "Ce dossier n'est plus synchronisé. Ses fichiers sont ici, et dans le bucket.",
                        ),
                        cx,
                    ),
                    Err(e) => this.say(Tone::Failed, e.to_string(), cx),
                }
            })
            .ok();
        })
        .detach();
    }

    /// `root` is the open vault, whatever way leads to it.
    pub(super) fn is_synced_root(&self, root: &Path) -> bool {
        self.vault.as_deref().is_some_and(|vault| real(vault) == real(root))
    }
}

/// The devices of the vault, and which is this one.
async fn list(this: &gpui::WeakEntity<Shell>, cx: &mut gpui::AsyncApp) -> Result<Vec<(Member, bool)>, SyncError> {
    let hand = Hand::take(this, cx).await?;
    let fresh = matches!(hand, Hand::Aside(_));
    let read = move |engine: &mut Engine| {
        if fresh {
            futures::executor::block_on(engine.catch_up())?;
        }
        let me = engine.me();
        let members = engine.saved().roster.members.iter().filter(|member| member.until.is_none());
        Ok(members.map(|member| (member.clone(), member.id == me)).collect())
    };
    hand.ask(this, cx, read).await
}
