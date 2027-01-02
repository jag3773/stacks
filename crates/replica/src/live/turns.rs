use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use futures::executor::block_on;
use logic::path::VaultPath;
use store::watch::{Seen, Watch, watch};
use sync::{
    BucketError, FolderError, SyncError,
    doors::Clock,
    engine::{Ask, Engine, Report, Step},
};

use super::{Board, Message, Phase};
use crate::{SystemClock, VaultFolder, following::Following};

const GATHER: Duration = Duration::from_millis(1_500);
pub const POLL: Duration = Duration::from_secs(5);
const WHOLE: Duration = Duration::from_secs(3_600);
const BLIND: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(3);
const LONGEST: Duration = Duration::from_secs(300);
const RESTLESS: Duration = Duration::from_secs(60);
const CONFLICTS: usize = 100;

struct Times {
    paths: Option<Instant>,
    again: Option<Instant>,
    poll: Instant,
    whole: Instant,
}

pub(super) struct Loop {
    engine: Engine,
    folder: VaultFolder,
    following: Following,
    board: Board,
    sender: Sender<Message>,
    wait: Duration,
    paths: BTreeSet<VaultPath>,
    again: BTreeSet<VaultPath>,
    calm: Duration,
}

impl Loop {
    pub(super) fn new(
        engine: Engine,
        folder: VaultFolder,
        following: Following,
        board: Board,
        sender: Sender<Message>,
    ) -> Loop {
        Loop {
            engine,
            folder,
            following,
            board,
            sender,
            wait: AGAIN,
            paths: BTreeSet::new(),
            again: BTreeSet::new(),
            calm: AGAIN,
        }
    }

    pub(super) fn run(mut self, messages: &Receiver<Message>) {
        let mut watched = self.watch();
        let now = Instant::now();
        let mut times = Times { paths: None, again: None, poll: now, whole: now };
        let mut stopped = false;
        loop {
            let soonest = [times.paths, times.again].into_iter().flatten().min();
            let next = soonest.unwrap_or(times.poll).min(times.poll).min(times.whole);
            let message = match stopped {
                true => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                false => messages.recv_timeout(next.saturating_duration_since(Instant::now())),
            };
            match message {
                Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(Message::Seen(Seen::Paths(paths))) => {
                    self.paths.extend(paths.into_iter().filter(|path| !self.again.contains(path)));
                    if !self.paths.is_empty() {
                        times.paths.get_or_insert(Instant::now() + GATHER);
                    }
                    continue;
                }
                Ok(Message::Seen(Seen::Lost)) => {
                    times.whole = Instant::now();
                    if stopped {
                        continue;
                    }
                }
                Ok(Message::Do(work)) => {
                    work(&mut self.engine);
                    continue;
                }
                Ok(Message::Now { deletions: sure }) => {
                    if sure {
                        self.engine.confirm_missing();
                    }
                    self.wait = AGAIN;
                    (times.whole, stopped) = (Instant::now(), false);
                    self.begin();
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let now = Instant::now();
            let followed = self.following.follow(&mut self.engine);
            if matches!(followed, Ok(Some(_))) {
                watched = self.watch();
                (times.whole, stopped) = (now, false);
            }
            let (whole, due) = (times.whole <= now, times.paths.is_some_and(|t| t <= now));
            let calm = whole || times.again.is_some_and(|t| t <= now);
            if !(whole || due || calm || times.poll <= now) {
                continue;
            }
            let mut taken = if due || whole { std::mem::take(&mut self.paths) } else { BTreeSet::new() };
            if calm {
                taken.append(&mut self.again);
            }
            let ask = match whole {
                true => Ask { brief: true, ..Ask::everything() },
                false => Ask { brief: true, ..Ask::some(taken.iter().cloned().collect()) },
            };
            let done = followed.and_then(|_| block_on(self.engine.pass(&ask)));
            let now = Instant::now();
            let more = done.as_ref().is_ok_and(|report| report.more);
            times.poll = if more { now } else { now + POLL };
            match done {
                Ok(report) if report.paused.is_none() => {
                    if whole {
                        let blind = watched.as_ref().is_none_or(|w| w.missed() > 0);
                        times.whole = now + if blind { BLIND } else { WHOLE };
                    }
                    if due || whole {
                        times.paths = None;
                    }
                    if calm {
                        times.again = None;
                    }
                    self.wait = AGAIN;
                    self.again.extend(report.again.iter().cloned());
                    if self.again.is_empty() {
                        self.calm = AGAIN;
                    } else if times.again.is_none() {
                        times.again = Some(now + self.calm);
                        self.calm = (2 * self.calm).min(RESTLESS);
                    }
                    self.agreed(report, &ask);
                }
                Ok(report) => {
                    times.whole = now + AGAIN;
                    (times.poll, times.paths, times.again) = (times.whole, None, None);
                    self.board.set(|s| s.phase = report.paused.map_or(Phase::UpToDate, Phase::Paused));
                }
                Err(SyncError::Stopped) => return,
                Err(e) => {
                    self.paths.extend(taken);
                    if e == SyncError::Folder(FolderError::Gone) && self.find_again() {
                        watched = self.watch();
                        (times.whole, times.poll) = (now, now);
                        continue;
                    }
                    stopped = !may_pass(&e);
                    let then = now + self.longer();
                    times.poll = then;
                    times.paths = (!self.paths.is_empty()).then_some(then);
                    times.again = (!self.again.is_empty()).then_some(then);
                    times.whole = if whole { then } else { times.whole.max(then) };
                    self.board.set(|s| s.phase = if stopped { Phase::Stopped(e) } else { Phase::Waiting(e) });
                }
            }
        }
    }

    fn begin(&self) {
        self.board.set(|s| s.phase = Phase::Working(Step::Looking));
    }

    fn longer(&mut self) -> Duration {
        let now = self.wait;
        self.wait = (2 * now).min(LONGEST);
        now
    }

    fn find_again(&mut self) -> bool {
        let Ok(folder) = self.folder.again() else { return false };
        let back = self.engine.back_in(Arc::new(folder.clone()));
        if back {
            self.folder = folder;
        }
        back
    }

    fn watch(&self) -> Option<Watch> {
        let sender = self.sender.clone();
        let vault = self.folder.watched(self.engine.rules()).ok()?;
        watch(&vault, &[], move |seen| drop(sender.send(Message::Seen(seen))))
    }

    fn agreed(&self, report: Report, asked: &Ask) {
        let rows = &self.engine.saved().rows;
        let files = rows.values().filter(|row| row.there().is_some()).count();
        let left_out = rows.values().filter(|row| row.left_out && row.there().is_some()).count();
        self.board.set(|status| {
            if !report.more {
                status.phase = Phase::UpToDate;
                status.agreed_at = Some(SystemClock.now_ms());
            }
            (status.files, status.left_out) = (files, left_out);
            status.conflicts.extend(report.conflicts);
            let many = status.conflicts.len().saturating_sub(CONFLICTS);
            status.conflicts.drain(..many);
            match &asked.paths {
                None => (status.problems, status.skipped) = (report.problems, report.skipped),
                Some(_) => {
                    let new = |path: &VaultPath| report.problems.iter().any(|new| new.path == *path);
                    let pending = |path: &VaultPath| self.engine.is_refused(path) || self.again.contains(path);
                    status.problems.retain(|old| pending(&old.path) && !new(&old.path));
                    status.problems.extend(report.problems);
                }
            }
        });
    }
}

pub fn may_pass(e: &SyncError) -> bool {
    match e {
        SyncError::Bucket(e) => !matches!(e, BucketError::Refused(_) | BucketError::TooLarge),
        SyncError::Folder(_) | SyncError::State(_) | SyncError::InUse => true,
        _ => false,
    }
}
