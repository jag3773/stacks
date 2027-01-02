mod begin;
mod cargo;
mod contents;
mod large;
mod looking;
mod names;
mod plan;
mod pull;
mod refused;
mod rows;
mod send;
mod settle;
mod twice;

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use logic::{
    path::VaultPath,
    sync::{filter::Rules, git_state::Busy},
};

use crate::{
    crypto::identity::Identity,
    doors::{Bucket, Chance, Clock, Folder, KeyStore, State},
    error::SyncError,
    model::{Changes, DeviceId, Row, Saved, Secrets},
};

pub use begin::begin;
use large::Partial;
pub(crate) use pull::rotation;
use refused::Refused;

#[derive(Clone)]
pub struct Doors {
    pub folder: Arc<dyn Folder>,
    pub bucket: Arc<dyn Bucket>,
    pub keys: Arc<dyn KeyStore>,
    pub clock: Arc<dyn Clock>,
    pub chance: Arc<dyn Chance>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Looking,
    Reading,
    Receiving { done: usize, of: usize },
    Sending { done: usize, of: usize },
}

#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub paths: Option<Vec<VaultPath>>,
    pub deletions: bool,
    pub brief: bool,
}

impl Ask {
    pub fn everything() -> Ask {
        Ask::default()
    }

    pub fn some(paths: Vec<VaultPath>) -> Ask {
        Ask { paths: Some(paths), ..Ask::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: VaultPath,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub received: usize,
    pub sent: usize,
    pub trashed: usize,
    pub merged: usize,
    pub conflicts: Vec<VaultPath>,
    pub problems: Vec<Problem>,
    pub skipped: Vec<String>,
    pub paused: Option<Busy>,
    pub again: Vec<VaultPath>,
    pub more: bool,
}

type Tell = Arc<dyn Fn(Step) + Send + Sync>;

pub struct Engine {
    doors: Doors,
    state: Box<dyn State>,
    saved: Saved,
    secrets: Secrets,
    identity: Identity,
    rules: Rules,
    stop: Arc<AtomicBool>,
    tell: Tell,
    refused: Refused,
    unmarked: bool,
    partial: Option<Partial>,
    missing: BTreeSet<VaultPath>,
    sure: BTreeSet<VaultPath>,
    relettered: Option<[VaultPath; 2]>,
}

impl Engine {
    pub fn open(doors: Doors, mut state: Box<dyn State>, secrets: Secrets, rules: Rules) -> Result<Engine, SyncError> {
        let saved = state.load().map_err(SyncError::State)?;
        let identity = Identity::of(&secrets.identity);
        let (stop, tell): (_, Tell) = (Arc::default(), Arc::new(|_| {}));
        Ok(Engine {
            doors,
            state,
            saved,
            secrets,
            identity,
            rules,
            stop,
            tell,
            refused: Refused::default(),
            unmarked: true,
            partial: None,
            missing: BTreeSet::new(),
            sure: BTreeSet::new(),
            relettered: None,
        })
    }

    pub fn stopper(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) {
        self.stop = stop;
    }

    pub fn on_step(&mut self, tell: impl Fn(Step) + Send + Sync + 'static) {
        self.tell = Arc::new(tell);
    }

    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        self.unmarked = true;
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn saved(&self) -> &Saved {
        &self.saved
    }

    pub fn secrets(&self) -> &Secrets {
        &self.secrets
    }

    pub fn back_in(&mut self, folder: Arc<dyn Folder>) -> bool {
        let mut had = self.saved.rows.iter().filter(|(_, row)| row.local.is_some()).peekable();
        let back = had.peek().is_none() || had.any(|(path, _)| matches!(folder.look(path), Ok(Some(_))));
        if back {
            self.doors.folder = folder;
            self.partial = None;
        }
        back
    }

    pub fn me(&self) -> DeviceId {
        self.identity.id
    }

    pub(crate) fn identity(&self) -> &Identity {
        &self.identity
    }

    pub(crate) fn doors(&self) -> Doors {
        self.doors.clone()
    }

    pub async fn catch_up(&mut self) -> Result<(), SyncError> {
        self.pull().await
    }

    pub async fn pass(&mut self, ask: &Ask) -> Result<Report, SyncError> {
        let refused = self.refused.clone();
        let done = self.agree(ask).await;
        if done.is_err() {
            self.refused = refused;
        }
        done
    }

    async fn agree(&mut self, ask: &Ask) -> Result<Report, SyncError> {
        let mut report = Report::default();
        self.relettered = None;
        if self.unmarked {
            self.leave_out(&self.rules.clone())?;
            self.unmarked = false;
        }
        match &ask.paths {
            None => {
                self.check_head().await?;
                self.retry_all();
            }
            Some(paths) => self.release(paths),
        }
        self.pause(&mut report);
        if report.paused.is_some() {
            return Ok(report);
        }
        self.look(ask.paths.as_deref(), &mut report)?;
        let mut aside: BTreeSet<VaultPath> = report.again.iter().cloned().collect();
        let (mut sliced, mut noted) = (false, 0);
        loop {
            self.go_on()?;
            self.stick(&report, &mut noted);
            self.pull().await?;
            self.leave_refused(&mut aside);
            self.pause(&mut report);
            if report.paused.is_some() {
                return Ok(report);
            }
            let plan = self.plan(&mut aside, ask.deletions, &mut report)?;
            self.stick(&report, &mut noted);
            report.more = !plan.large.is_empty() && std::mem::replace(&mut sliced, true) && ask.brief;
            if plan.is_empty() || report.more {
                if !report.more {
                    self.forget_partial(&aside);
                }
                return Ok(report);
            }
            self.settle(&plan, &mut aside, &mut report).await?;
            if let Some(folders) = self.relettered.take() {
                let skipped = std::mem::take(&mut report.skipped);
                self.look(Some(&folders), &mut report)?;
                report.skipped = skipped;
                aside.extend(report.again.iter().cloned());
                continue;
            }
            self.send(&plan, &mut aside, &mut report).await?;
            self.settle_large(&plan, &mut aside, &mut report).await?;
        }
    }

    fn pause(&self, report: &mut Report) {
        report.paused = self.doors.folder.busy();
    }

    fn go_on(&self) -> Result<(), SyncError> {
        if self.stop.load(Ordering::Relaxed) { Err(SyncError::Stopped) } else { Ok(()) }
    }

    fn commit_row(&mut self, path: &VaultPath, row: Row) -> Result<(), SyncError> {
        self.commit(Changes { rows: vec![(path.clone(), row)], ..Changes::default() })
    }
}
