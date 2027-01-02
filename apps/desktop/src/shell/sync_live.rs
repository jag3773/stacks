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

const AGAIN: Duration = Duration::from_secs(10);
const LOOK: Duration = if cfg!(test) { Duration::from_millis(200) } else { Duration::from_secs(3600) };

#[derive(Default)]
pub(super) struct StacksSync {
    pub(super) settings: Option<Settings>,
    pub(super) unreadable: Option<SyncError>,
    live: Option<Running>,
    follows: Option<Task<()>>,
    pub(super) status: Option<Status>,
    pub(super) held: Option<SyncError>,
    pub(super) devices: Option<Vec<(Member, bool)>>,
    pub(super) reading: bool,
    pub(super) read_again: bool,
    missing_asked: bool,
    conflicts_told: HashSet<VaultPath>,
    stop_told: bool,
    wait_told: bool,
}

impl StacksSync {
    pub(super) fn live(&self) -> Option<&Live> {
        self.live.as_ref()?.live()
    }

    pub(super) fn is_free(&self) -> bool {
        let working = self.status.as_ref().is_none_or(|status| matches!(status.phase, Phase::Working(_)));
        self.live.is_some() && !working
    }

    pub(super) fn is_on(&self) -> bool {
        self.settings.as_ref().is_some_and(|settings| settings.on)
    }
}

impl Shell {
    pub(super) fn open_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stacks = StacksSync::default();
        let Some(root) = self.vault.clone() else { return };
        match Settings::load(&root) {
            Ok(settings) => self.stacks.settings = settings,
            Err(e) => self.stacks.unreadable = Some(e),
        }
        self.start_stacks(window, cx);
        cx.notify();
    }

    fn start_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.stacks.settings.as_ref().filter(|settings| settings.on) else { return };
        let root = settings.root.clone();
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

    fn follow_stacks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(status) = self.stacks.live().map(Live::status) else { return };
        if self.stacks.status.as_ref() == Some(&status) {
            return;
        }
        let before = self.stacks_said();
        let new: Vec<VaultPath> =
            status.conflicts.iter().filter(|copy| !self.stacks.conflicts_told.contains(copy)).cloned().collect();
        self.stacks.conflicts_told.extend(new.iter().cloned());
        let phase = status.phase.clone();
        let listed = |s: &Status| (s.files, s.left_out, s.problems.clone(), s.skipped.clone());
        let same = self.stacks.status.as_ref().is_some_and(|old| listed(old) == listed(&status));
        self.stacks.status = Some(status);
        self.say_conflicts(&new, cx);
        match &phase {
            Phase::Stopped(SyncError::ManyDeletions(missing)) => {
                let free = self.dialog.is_none() && self.palette.is_none();
                match (std::mem::replace(&mut self.stacks.missing_asked, true), free) {
                    (true, _) => {}
                    (false, true) => self.ask_missing(*missing, window, cx),
                    (false, false) => self.say_stopped(&SyncError::ManyDeletions(*missing), cx),
                }
            }
            Phase::Stopped(e) if !self.stacks.stop_told => {
                self.stacks.stop_told = true;
                self.say_stopped(&e.clone(), cx);
            }
            Phase::Waiting(e) => self.say_waits(&e.clone(), cx),
            Phase::UpToDate => {
                (self.stacks.missing_asked, self.stacks.stop_told, self.stacks.wait_told) = (false, false, false)
            }
            _ => {}
        }
        if !same || !new.is_empty() || before != self.stacks_said() || self.pane().settings() {
            cx.notify();
        }
    }

    pub(super) fn say_waits(&mut self, why: &SyncError, cx: &mut Context<Self>) {
        if needs_user(why, self.stacks.settings.as_ref()) && !std::mem::replace(&mut self.stacks.wait_told, true) {
            self.say(Tone::Failed, logic::lang::colon(tr("Sync waits", "La synchronisation attend"), why), cx);
        }
    }

    pub(super) fn stop_stacks(&mut self) {
        let (settings, unreadable) = (self.stacks.settings.take(), self.stacks.unreadable.take());
        self.stacks = StacksSync { settings, unreadable, ..StacksSync::default() };
    }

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

    pub(super) fn set_stacks_rules(
        &mut self,
        lines: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let rules = Rules::parse(&lines).map_err(|e| e.to_string())?;
        if self.stacks.settings.as_ref().is_some_and(|settings| settings.rules != lines) {
            if let Some(claim) = self.claimed() {
                return Err(claim.text().into());
            }
            self.change_stacks(|settings| settings.rules = lines).map_err(|e| e.to_string())?;
            match self.stacks.live() {
                Some(live) => live.set_rules(rules),
                None => self.start_stacks(window, cx),
            }
        }
        Ok(())
    }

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

    pub(super) fn confirm_missing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_again(true, window, cx);
    }

    fn look_again(&mut self, deletions: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(live) = self.stacks.live() else {
            if self.stacks.follows.is_some() && self.stacks.held.is_none() {
                return self.say(Tone::Info, tr("Sync is starting…", "La synchronisation démarre…"), cx);
            }
            self.stop_stacks();
            return self.start_stacks(window, cx);
        };
        live.now(deletions);
        let done = live.with(|_| ());
        cx.spawn_in(window, async move |this, cx| {
            if heard(done, cx).await.is_none() {
                return;
            }
            this.update_in(cx, |this, window, cx| {
                (this.stacks.missing_asked, this.stacks.stop_told, this.stacks.wait_told) = (false, true, true);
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
