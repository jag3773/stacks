//! Stacks Sync while the window is open: it starts with a vault that has it, off the interface's thread, and ends when
//! the vault is left. The work is done by `replica::live`; this keeps its handle, and what it last said.
//!
//! What sync writes in the vault is a change made elsewhere, as any other: the watcher of the vault sees it, and the
//! open notes take it in. What is typed reaches sync in the same way, once it is saved.

use std::collections::HashSet;

use ::sync::{Member, SyncError};
use logic::{path::VaultPath, sync::filter::Rules};
use platform::signal::Signal;
use replica::{
    live::{Live, Phase, Status, may_pass},
    settings::Settings,
};

use super::{
    sync_hand::{Running, heard},
    sync_state::needs_user,
    sync_turn::{Turn, claim_on},
    *,
};

/// Between two tries to start: another program has the folder, or its disk is not there.
const AGAIN: Duration = Duration::from_secs(10);
/// Sync says itself when something changes. Tests run on one thread, which no other may wake: there, it is looked at.
const LOOK: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(3600) };

/// Stacks Sync, for the open vault.
#[derive(Default)]
pub(super) struct StacksSync {
    /// `None`: this vault is not synced.
    pub(super) settings: Option<Settings>,
    /// The settings are there and cannot be read.
    pub(super) unread: Option<SyncError>,
    live: Option<Running>,
    /// Starts it, then follows it. Dropped, both end.
    follows: Option<Task<()>>,
    pub(super) status: Option<Status>,
    /// Why it has not started.
    pub(super) held: Option<SyncError>,
    /// The devices of the vault, once read, and which is this one.
    pub(super) devices: Option<Vec<(Member, bool)>>,
    /// They are being read, and were asked for again meanwhile.
    pub(super) reading: bool,
    pub(super) read_again: bool,
    /// The question about missing files was asked: once for each stop.
    asked: bool,
    /// Conflict copies already told.
    told: HashSet<VaultPath>,
    /// The stop was said in a message.
    said: bool,
    /// So was a wait that only the user can end.
    warned: bool,
}

impl StacksSync {
    pub(super) fn live(&self) -> Option<&Live> {
        self.live.as_ref()?.live()
    }

    /// It runs, and would answer soon.
    pub(super) fn is_free(&self) -> bool {
        let working = self.status.as_ref().is_none_or(|status| matches!(status.phase, Phase::Working(_)));
        self.live.is_some() && !working
    }

    pub(super) fn is_on(&self) -> bool {
        self.settings.as_ref().is_some_and(|settings| settings.on)
    }
}

impl Shell {
    /// Reads how the open vault is synced, and starts if it is. What ran for another vault ends.
    pub(super) fn open_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stacks = StacksSync::default();
        let Some(root) = self.vault.clone() else { return };
        match Settings::load(&root) {
            Ok(settings) => self.stacks.settings = settings,
            Err(e) => self.stacks.unread = Some(e),
        }
        self.start_stacks(window, cx);
        cx.notify();
    }

    fn start_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.stacks.settings.as_ref().filter(|settings| settings.on) else { return };
        let root = settings.root.clone();
        // What claims the folder opens its sync again when it is done.
        if claim_on(&root).is_some() {
            return;
        }
        self.stacks.follows = Some(cx.spawn_in(window, async move |this, cx| {
            let signal = Arc::new(Signal::default());
            loop {
                let turn = Turn::wait(&root, cx).await;
                let (root, signal) = (root.clone(), signal.clone());
                let start = async move { Running::start(&root, turn, signal) };
                match cx.background_executor().spawn(start).await {
                    Ok((running, settings)) => {
                        let kept = this.update(cx, |this, _| {
                            (this.stacks.live, this.stacks.held) = (Some(running), None);
                            this.stacks.settings = Some(settings);
                        });
                        if kept.is_err() {
                            return;
                        }
                        break;
                    }
                    Err(e) => {
                        let again = may_pass(&e);
                        let held = this.update(cx, |this, cx| {
                            if this.stacks.held.as_ref() != Some(&e) {
                                match again {
                                    true => this.say_waits(&e, cx),
                                    false => this.say_stopped(&e, cx),
                                }
                                this.stacks.held = Some(e);
                                cx.notify();
                            }
                        });
                        if held.is_err() || !again {
                            return;
                        }
                        cx.background_executor().timer(AGAIN).await;
                    }
                }
            }
            while this.update_in(cx, |this, window, cx| this.follow_stacks(window, cx)).is_ok() {
                signal.wait(cx.background_executor().timer(LOOK)).await;
            }
        }));
    }

    /// Takes in what sync last said. Only what needs the user makes a message.
    fn follow_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.stacks.live().map(Live::status) else { return };
        if self.stacks.status.as_ref() == Some(&status) {
            return;
        }
        let before = self.stacks_said();
        let new: Vec<VaultPath> =
            status.conflicts.iter().filter(|copy| !self.stacks.told.contains(copy)).cloned().collect();
        self.stacks.told.extend(new.iter().cloned());
        let phase = status.phase.clone();
        let listed = |s: &Status| (s.files, s.left_out, s.problems.clone(), s.skipped.clone());
        let same = self.stacks.status.as_ref().is_some_and(|old| listed(old) == listed(&status));
        self.stacks.status = Some(status);
        self.say_conflicts(&new, cx);
        match &phase {
            Phase::Stopped(SyncError::ManyDeletions(missing)) => {
                // Not over something being typed in another question: a message says it, and « Sync now » asks.
                let free = self.dialog.is_none() && self.palette.is_none();
                match (std::mem::replace(&mut self.stacks.asked, true), free) {
                    (true, _) => {}
                    (false, true) => self.ask_missing(*missing, window, cx),
                    (false, false) => self.say_stopped(&SyncError::ManyDeletions(*missing), cx),
                }
            }
            Phase::Stopped(e) if !self.stacks.said => {
                self.stacks.said = true;
                self.say_stopped(&e.clone(), cx);
            }
            Phase::Waiting(e) => self.say_waits(&e.clone(), cx),
            Phase::UpToDate => (self.stacks.asked, self.stacks.said, self.stacks.warned) = (false, false, false),
            _ => {}
        }
        // It agrees with the bucket every few seconds: drawn again only if that is on screen.
        if !same || !new.is_empty() || before != self.stacks_said() || self.pane().settings() {
            cx.notify();
        }
    }

    /// A wait that time does not end by itself is told, once.
    pub(super) fn say_waits(&mut self, why: &SyncError, cx: &mut Context<Self>) {
        if needs_user(why, self.stacks.settings.as_ref()) && !std::mem::replace(&mut self.stacks.warned, true) {
            self.say(Tone::Failed, logic::lang::colon(tr("Sync waits", "La synchronisation attend"), why), cx);
        }
    }

    /// Ends what runs, and forgets what it said. The settings stay.
    pub(super) fn stop_stacks(&mut self) {
        let (settings, unread) = (self.stacks.settings.take(), self.stacks.unread.take());
        self.stacks = StacksSync { settings, unread, ..StacksSync::default() };
    }

    /// Changes the settings, from what the file says now: `stacks-sync` writes it too.
    pub(super) fn change_stacks(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), SyncError> {
        let Some(root) = self.stacks.settings.as_ref().map(|settings| settings.root.clone()) else {
            return Err(SyncError::Stopped);
        };
        let Some(mut settings) = Settings::load(&root)? else { return Err(SyncError::Stopped) };
        change(&mut settings);
        settings.save()?;
        self.stacks.settings = Some(settings);
        Ok(())
    }

    /// Applies the rules at once, and keeps them. An error says why they are refused.
    pub(super) fn set_stacks_rules(
        &mut self,
        lines: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let rules = Rules::parse(&lines).map_err(|e| e.to_string())?;
        if self.stacks.settings.as_ref().is_some_and(|settings| settings.rules != lines) {
            // It ends in the settings it began with, or in none.
            if let Some(claim) = self.claimed() {
                return Err(claim.text().into());
            }
            self.change_stacks(|settings| settings.rules = lines).map_err(|e| e.to_string())?;
            match self.stacks.live() {
                Some(live) => live.set_rules(rules),
                // One that is starting has read the old ones: it is dropped for another.
                None => self.start_stacks(window, cx),
            }
        }
        Ok(())
    }

    /// Pauses the sync of this vault, or takes it up again. The choice is kept.
    pub(super) fn pause_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stacks.settings.is_none() {
            return self.set_up_stacks(window, cx);
        }
        if self.say_claimed(cx) {
            return;
        }
        let on = !self.stacks.is_on();
        if let Err(e) = self.change_stacks(|settings| settings.on = on) {
            return self.say(Tone::Failed, e.to_string(), cx);
        }
        self.stop_stacks();
        self.start_stacks(window, cx);
        let said = match on {
            true => tr("Sync goes on", "La synchronisation reprend"),
            false => tr("Sync is paused", "La synchronisation est en pause"),
        };
        self.say(Tone::Done, said, cx);
        cx.notify();
    }

    /// « Sync now »: what is typed is saved, everything is looked at, and what came of it is said.
    pub(super) fn stacks_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.stacks.settings.is_none() {
            return self.set_up_stacks(window, cx);
        }
        if self.say_claimed(cx) {
            return;
        }
        if !self.stacks.is_on() {
            return self.pause_stacks(window, cx);
        }
        self.flush(cx);
        self.look_again(false, window, cx);
    }

    /// The user said the missing files were deleted on purpose.
    pub(super) fn confirm_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_again(true, window, cx);
    }

    fn look_again(&mut self, deletions: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = self.stacks.live() else {
            // It is starting: another start would only wait for this one.
            if self.stacks.follows.is_some() && self.stacks.held.is_none() {
                return self.say(Tone::Info, tr("Sync is starting…", "La synchronisation démarre…"), cx);
            }
            // It did not start: now is a new try, and why it cannot is said.
            self.stop_stacks();
            return self.start_stacks(window, cx);
        };
        live.now(deletions);
        // Answered after the pass: messages are taken in order.
        let done = live.with(|_| ());
        cx.spawn_in(window, async move |this, cx| {
            if heard(done, cx).await.is_none() {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                // Still missing files: the question is asked again, since the user asked for this pass.
                (this.stacks.asked, this.stacks.said, this.stacks.warned) = (false, true, true);
                this.stacks.status = None;
                this.follow_stacks(window, cx);
                if let Some(said) = this.stacks_said().filter(|_| this.dialog.is_none()) {
                    this.say(said.tone(), said.text, cx);
                }
            })
            .ok();
        })
        .detach();
    }
}
