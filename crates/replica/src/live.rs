//! Sync as long as the program runs: on a thread of its own, after each change of the folder, at each new entry of the
//! log, and over everything from time to time. Both programs run this loop and no other.

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread::JoinHandle,
};

use futures::channel::oneshot;
use logic::{
    path::VaultPath,
    sync::{filter::Rules, git_state::Busy},
};
use store::watch::Seen;
use sync::{
    SyncError,
    engine::{Engine, Problem, Step},
};

use crate::{settings::Settings, setup};

mod turns;

pub use turns::{POLL, may_pass};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Working(Step),
    /// The folder and the log agree.
    UpToDate,
    /// Git is at work in the folder.
    Paused(Busy),
    /// Something that may pass: another try is planned.
    Waiting(SyncError),
    /// Nothing more is done until the user does something about it.
    Stopped(SyncError),
}

/// What the user can be shown at any moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    /// When the folder and the log last agreed, in milliseconds since 1970.
    pub agreed_at: Option<i64>,
    pub problems: Vec<Problem>,
    pub skipped: Vec<String>,
    /// The newest conflict copies made since the program started.
    pub conflicts: Vec<VaultPath>,
    /// Files in the vault, and those this device leaves out.
    pub files: usize,
    pub left_out: usize,
}

type Work = Box<dyn FnOnce(&mut Engine) + Send>;

enum Message {
    Seen(Seen),
    /// Everything, now.
    Now {
        deletions: bool,
    },
    Rules(Rules),
    Do(Work),
    Stop,
}

/// A vault being synced. Dropping it ends the work between two files, and waits for that.
pub struct Live {
    send: Sender<Message>,
    status: Arc<Mutex<Status>>,
    stopper: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Live {
    /// Starts syncing. `tell` is called from the sync thread each time the status changes.
    pub fn start(settings: &Settings, tell: impl Fn(&Status) + Send + Sync + 'static) -> Result<Live, SyncError> {
        let opened = setup::open(settings)?;
        let rules = settings.rules()?;
        Ok(Live::run(opened, rules, tell))
    }

    fn run(opened: setup::Opened, rules: Rules, tell: impl Fn(&Status) + Send + Sync + 'static) -> Live {
        let setup::Opened { mut engine, folder, lock } = opened;
        let status = Arc::new(Mutex::new(Status {
            phase: Phase::Working(Step::Looking),
            agreed_at: None,
            problems: Vec::new(),
            skipped: Vec::new(),
            conflicts: Vec::new(),
            files: 0,
            left_out: 0,
        }));
        let board = Board { status: status.clone(), tell: Arc::new(tell) };
        let steps = board.clone();
        engine.on_step(move |step| steps.set(|s| s.phase = Phase::Working(step)));
        let (stopper, (send, messages)) = (engine.stopper(), mpsc::channel());
        let sender = send.clone();
        let thread = std::thread::spawn(move || {
            // Held as long as the engine runs: two programs never sync one vault at once.
            let _lock = lock;
            turns::Loop::new(engine, folder, rules, board, sender).run(&messages);
        });
        Live { send, status, stopper, thread: Some(thread) }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Looks at everything now. `deletions`: the user said the missing files were deleted on purpose.
    pub fn now(&self, deletions: bool) {
        self.send.send(Message::Now { deletions }).ok();
    }

    pub fn set_rules(&self, rules: Rules) {
        self.send.send(Message::Rules(rules)).ok();
    }

    /// Runs something on the sync thread between two passes: letting a device in, listing them. An error if the thread
    /// ended first.
    pub fn with<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Engine) -> T + Send + 'static,
    ) -> oneshot::Receiver<T> {
        let (answer, receive) = oneshot::channel();
        let work = Box::new(move |engine: &mut Engine| drop(answer.send(work(engine))));
        self.send.send(Message::Do(work)).ok();
        receive
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stopper.store(true, Ordering::Relaxed);
        self.send.send(Message::Stop).ok();
        if let Some(thread) = self.thread.take() {
            thread.join().ok();
        }
    }
}

#[derive(Clone)]
struct Board {
    status: Arc<Mutex<Status>>,
    tell: Arc<dyn Fn(&Status) + Send + Sync>,
}

impl Board {
    fn set(&self, change: impl FnOnce(&mut Status)) {
        let (old, new) = {
            let mut status = self.status.lock().unwrap_or_else(PoisonError::into_inner);
            let old = status.clone();
            change(&mut status);
            (old, status.clone())
        };
        if old != new {
            (self.tell)(&new);
        }
    }
}

#[cfg(test)]
mod tests;
