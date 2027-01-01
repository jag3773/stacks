//! When the sync thread does what: the turns of `Live`.

use std::{
    collections::BTreeSet,
    sync::{
        Arc,
        mpsc::{Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};

use futures::executor::block_on;
use logic::{path::VaultPath, sync::filter::Rules};
use store::watch::{Seen, Watch, watch};
use sync::{
    BucketError, FolderError, SyncError,
    doors::Clock,
    engine::{Ask, Engine, Report, Step},
};

use super::{Board, Message, Phase};
use crate::{SystemClock, VaultFolder};

/// A note is often saved several times in a row: they are sent together.
const QUIET: Duration = Duration::from_millis(1_500);
/// How often the log is asked for what other devices wrote.
pub const POLL: Duration = Duration::from_secs(5);
/// How often everything is looked at, in case the system told nothing of a change.
const WHOLE: Duration = Duration::from_secs(3_600);
/// The same where the system cannot tell of changes: a network folder, or too many folders to watch.
const BLIND: Duration = Duration::from_secs(60);
/// While git works, and after an error: doubled each time, up to a limit.
const AGAIN: Duration = Duration::from_secs(3);
const LONGEST: Duration = Duration::from_secs(300);
/// The longest wait before another look at a file that changes each time it is read, as a recording under way.
const RESTLESS: Duration = Duration::from_secs(60);
/// Conflict copies remembered for the status.
const CONFLICTS: usize = 100;

/// When to do what next.
struct Times {
    /// For the paths seen, or for another try after an error.
    paths: Option<Instant>,
    /// For the files that changed while they were read.
    again: Option<Instant>,
    poll: Instant,
    whole: Instant,
}

pub(super) struct Loop {
    engine: Engine,
    folder: VaultFolder,
    rules: Rules,
    board: Board,
    sender: Sender<Message>,
    /// Before the next try, if this one fails.
    wait: Duration,
    /// Seen to change, and not synced yet.
    paths: BTreeSet<VaultPath>,
    /// Changed while they were read, or between the look and the write. They wait apart: nothing else waits for them.
    again: BTreeSet<VaultPath>,
    /// Before the next look at those.
    calm: Duration,
}

impl Loop {
    pub(super) fn new(
        engine: Engine,
        folder: VaultFolder,
        rules: Rules,
        board: Board,
        sender: Sender<Message>,
    ) -> Loop {
        Loop {
            engine,
            folder,
            rules,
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
        // Set by an error no time will settle.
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
                        times.paths.get_or_insert(Instant::now() + QUIET);
                    }
                    continue;
                }
                Ok(Message::Seen(Seen::Lost)) => {
                    times.whole = Instant::now();
                    // As above: what stopped the sync is the user's to settle, and a question they may be reading says
                    // how many files it is about.
                    if stopped {
                        continue;
                    }
                }
                Ok(Message::Do(work)) => {
                    work(&mut self.engine);
                    continue;
                }
                Ok(Message::Rules(rules)) => {
                    self.engine.set_rules(rules.clone());
                    self.rules = rules;
                    watched = self.watch();
                    (times.whole, stopped) = (Instant::now(), false);
                    self.begin();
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
            let done = block_on(self.engine.pass(&ask));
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
                // Git changes many files, and some of it is not seen: everything is looked at once it is done.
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
                    // What was asked is asked again, and nothing else meanwhile.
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

    /// The user asked: that is seen at once. The bucket may take half a minute to say that it is away.
    fn begin(&self) {
        self.board.set(|s| s.phase = Phase::Working(Step::Looking));
    }

    /// The time to wait now, and twice as long the next time.
    fn longer(&mut self) -> Duration {
        let now = self.wait;
        self.wait = (2 * now).min(LONGEST);
        now
    }

    /// The disk may be back, and the system take it for another one.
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
        let vault = self.folder.watched(&self.rules).ok()?;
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
                // A look at some files says nothing of the others, but what stood in their way may be gone.
                Some(_) => {
                    let new = |path: &VaultPath| report.problems.iter().any(|new| new.path == *path);
                    status.problems.retain(|old| self.engine.is_refused(&old.path) && !new(&old.path));
                    status.problems.extend(report.problems);
                }
            }
        });
    }
}

/// Time may settle it, or what the user does elsewhere: another try is worth planning. A vault that was set up worked
/// once, so a server that answers nothing known, or that nobody vouches for, is most often a network in between: the
/// sign-in page of a hotel. A clock is wrong until a small computer has asked for the time.
pub fn may_pass(e: &SyncError) -> bool {
    match e {
        SyncError::Bucket(e) => !matches!(e, BucketError::Refused(_) | BucketError::TooLarge),
        // The disk may be plugged in again.
        SyncError::Folder(_) | SyncError::State(_) | SyncError::InUse => true,
        _ => false,
    }
}
