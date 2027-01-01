//! One pass of sync: look at the folder, read the log, settle every difference, send what is new. Each step leaves the
//! folder, the state and the bucket valid, and a pass cut short anywhere is completed by the next one.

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

/// The outside, as `doors` describes it.
#[derive(Clone)]
pub struct Doors {
    pub folder: Arc<dyn Folder>,
    /// Patient already: an error from it ends the pass.
    pub bucket: Arc<dyn Bucket>,
    pub keys: Arc<dyn KeyStore>,
    pub clock: Arc<dyn Clock>,
    pub chance: Arc<dyn Chance>,
}

/// What a pass does now, for a progress line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Looking,
    Reading,
    Receiving { done: usize, of: usize },
    Sending { done: usize, of: usize },
}

/// What a pass is asked.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    /// The files and folders that may have changed; `None`: all of them.
    pub paths: Option<Vec<VaultPath>>,
    /// The user said that whatever is missing was deleted on purpose.
    pub deletions: bool,
    /// To answer between two slices of a large file, with `Report::more`: the caller sees what changed meanwhile.
    pub brief: bool,
}

impl Ask {
    pub fn everything() -> Ask {
        Ask::default()
    }

    /// Only reads the log, unless there are paths to look at.
    pub fn some(paths: Vec<VaultPath>) -> Ask {
        Ask { paths: Some(paths), ..Ask::default() }
    }
}

/// A file that could not be synced. The others were.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub path: VaultPath,
    pub why: String,
}

/// What a pass did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub received: usize,
    pub sent: usize,
    /// Deleted on another device, and moved to the trash here.
    pub trashed: usize,
    pub merged: usize,
    /// The copies made because two versions could not be merged.
    pub conflicts: Vec<VaultPath>,
    pub problems: Vec<Problem>,
    /// What no path can hold or sync does not follow: links, mostly.
    pub skipped: Vec<String>,
    /// Git is at work in the folder: nothing in it was touched.
    pub paused: Option<Busy>,
    /// Files that changed while they were read: another pass is needed soon.
    pub again: Vec<VaultPath>,
    /// A large file is being received: another pass goes on with it, and can start at once.
    pub more: bool,
}

type Tell = Arc<dyn Fn(Step) + Send + Sync>;

/// One vault on this device.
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
    /// The rules are new, and the files they leave out not written down yet.
    unmarked: bool,
    partial: Option<Partial>,
    /// The files `SyncError::ManyDeletions` last counted, and those the user then said were deleted on purpose.
    missing: BTreeSet<VaultPath>,
    sure: BTreeSet<VaultPath>,
    /// A folder that took other letters with one of its files, on a disk that ignores them: its old name, and the new.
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

    /// Set to true, it ends the pass between two files.
    pub fn stopper(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    /// The same, told by a flag that others look at too: the waits of `Patient`.
    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) {
        self.stop = stop;
    }

    pub fn on_step(&mut self, tell: impl Fn(Step) + Send + Sync + 'static) {
        self.tell = Arc::new(tell);
    }

    /// The next pass must look at everything: what the new rules let in was never seen.
    pub fn set_rules(&mut self, rules: Rules) {
        self.rules = rules;
        self.unmarked = true;
    }

    /// What is known of every path, those this device leaves out included.
    pub fn saved(&self) -> &Saved {
        &self.saved
    }

    pub fn secrets(&self) -> &Secrets {
        &self.secrets
    }

    /// The same folder, found again after its disk was away. Refused if it holds none of the files it had: what stands
    /// there may be the empty place the disk is mounted on.
    pub fn back_in(&mut self, folder: Arc<dyn Folder>) -> bool {
        let mut had = self.saved.rows.iter().filter(|(_, row)| row.local.is_some()).peekable();
        let back = had.peek().is_none() || had.any(|(path, _)| matches!(folder.look(path), Ok(Some(_))));
        if back {
            self.doors.folder = folder;
            self.partial = None;
        }
        back
    }

    /// This device, among those of the vault.
    pub fn me(&self) -> DeviceId {
        self.identity.id
    }

    pub(crate) fn identity(&self) -> &Identity {
        &self.identity
    }

    pub(crate) fn doors(&self) -> Doors {
        self.doors.clone()
    }

    /// Reads the log to its end, and touches nothing in the folder: who is in the vault, and what it holds.
    pub async fn catch_up(&mut self) -> Result<(), SyncError> {
        self.pull().await
    }

    /// Looks, reads, settles and sends, until the folder and the log agree.
    pub async fn pass(&mut self, ask: &Ask) -> Result<Report, SyncError> {
        let refused = self.refused.clone();
        let done = self.agree(ask).await;
        if done.is_err() {
            // Its report is lost, and nobody was told of what it met: the next one meets it again.
            self.refused = refused;
        }
        done
    }

    async fn agree(&mut self, ask: &Ask) -> Result<Report, SyncError> {
        let mut report = Report::default();
        self.relettered = None;
        if self.unmarked {
            self.mark_left_out()?;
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
        // Paths this pass can do no more about: a name the disk refuses, a file being written.
        let mut aside: BTreeSet<VaultPath> = report.again.iter().cloned().collect();
        let (mut sliced, mut noted) = (false, 0);
        loop {
            self.go_on()?;
            self.stick(&report, &mut noted);
            self.pull().await?;
            self.leave_refused(&mut aside);
            // A merge may have begun while the files were read: what was read may hold its markers.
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
            // The rest of the plan names files that the disk has just called otherwise.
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
