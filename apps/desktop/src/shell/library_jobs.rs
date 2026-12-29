//! Work of the library that takes time: one job at a time, off the UI thread, each with a message that says how far
//! it is and stops it.

use std::{
    collections::{BTreeSet, VecDeque},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use ::library::traits::LibraryError;
use futures::future::{BoxFuture, Either, select};
use host::Shelf;
use logic::lang::number;
use store::VaultPath;

use super::*;

/// Jobs that wait for their turn; one more is refused.
const QUEUE: usize = 8;
/// Between two looks at how far a job is.
const BEAT: Duration = Duration::from_millis(100);

/// How far a job is, told by the job, and whether it is asked to stop, looked at by the job between two notes. Never
/// `Library::cancel`, which stops the library for good.
#[derive(Clone, Default)]
pub(super) struct Ticker(Arc<Progress>);

#[derive(Default)]
struct Progress {
    done: AtomicUsize,
    total: AtomicUsize,
    stop: AtomicBool,
}

impl Ticker {
    pub(super) fn at(&self, done: usize, total: usize) {
        self.0.done.store(done, Ordering::Relaxed);
        self.0.total.store(total, Ordering::Relaxed);
    }

    pub(super) fn stopped(&self) -> bool {
        self.0.stop.load(Ordering::Relaxed)
    }

    pub(super) fn stop(&self) {
        self.0.stop.store(true, Ordering::Relaxed);
    }

    /// `Importing: 40 of 214`.
    fn said(&self, label: &str) -> String {
        if self.stopped() {
            return logic::lang::colon(label, tr("stopping after this note", "arrêt après cette note"));
        }
        match self.0.total.load(Ordering::Relaxed) {
            0 => format!("{label}…"),
            total => {
                let done = number(self.0.done.load(Ordering::Relaxed));
                logic::lang::colon(label, format!("{done} {} {}", tr("of", "sur"), number(total)))
            }
        }
    }
}

/// What to say of a job that ended, and what to open.
pub(super) struct Finished {
    pub(super) tone: Tone,
    pub(super) text: String,
    pub(super) undo: Option<Undo>,
    pub(super) offer: Option<Offer>,
    pub(super) open: Option<VaultPath>,
}

impl Finished {
    pub(super) fn said(tone: Tone, text: impl Into<String>) -> Finished {
        Finished { tone, text: text.into(), undo: None, offer: None, open: None }
    }

    /// With the way back, when the library kept one.
    pub(super) fn undoable(tone: Tone, text: String, kept: ::library::library::Kept) -> Finished {
        let undo = kept.is_whole().then_some(Undo::Library(kept));
        Finished { undo, ..Finished::said(tone, text) }
    }
}

/// Starts a job, or ends it before it began when it was stopped (`true`).
type Start = Box<dyn FnOnce(&mut Shell, bool, &mut Window, &mut Context<Shell>)>;

/// The job under way and those that wait. Dropped with the library of its vault, which stops them.
#[derive(Default)]
pub(super) struct Jobs {
    waiting: VecDeque<(usize, Start)>,
    running: Option<(usize, String, Ticker)>,
    /// Those that go to their end once they began: `start_whole_job`.
    whole: BTreeSet<usize>,
}

impl Jobs {
    /// « Stop » does something: the job looks at its ticker, or still waits for its turn.
    pub(super) fn can_stop(&self, id: usize) -> bool {
        !self.whole.contains(&id) || self.running.as_ref().is_none_or(|job| job.0 != id)
    }
}

impl Drop for Jobs {
    fn drop(&mut self) {
        if let Some((_, _, ticker)) = &self.running {
            ticker.stop();
        }
    }
}

impl Shell {
    /// Has `work` done after the jobs already asked, then tells `end`. `false` when it cannot be. Before one that
    /// writes in notes that are there: `ready_for_library`. A job stopped before its turn ends with `Cancelled`.
    pub(super) fn start_job<T: Send + 'static>(
        &mut self,
        label: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<Shelf>, Ticker) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>
        + 'static,
    ) -> bool {
        let Some(shelf) = self.shelf_or_say(cx) else { return false };
        if self.library.jobs.waiting.len() >= QUEUE {
            let full = tr(
                "Too much is waiting already: try again once a job is done",
                "Trop de travaux attendent déjà : réessayez quand l'un sera fini",
            );
            self.say(Tone::Failed, full, cx);
            return false;
        }
        self.toasted += 1;
        let (id, label) = (self.toasted, label.into());
        let text = logic::lang::colon(&label, tr("waiting for its turn", "attend son tour"));
        self.push_toast(Toast { job: Some(id), ..Toast::new(id, Tone::Busy, text) }, None, cx);
        self.queue_job(id, label, shelf, work, end, window, cx);
        true
    }

    /// `start_job` for work that cannot be left half done, or that ends at once: its message offers to stop it only
    /// while it waits for its turn.
    pub(super) fn start_whole_job<T: Send + 'static>(
        &mut self,
        label: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<Shelf>) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>
        + 'static,
    ) -> bool {
        // The number `start_job` gives it.
        let id = self.toasted + 1;
        self.library.jobs.whole.insert(id);
        let began = self.start_job(label, window, cx, |shelf, _| work(shelf), end);
        if !began {
            self.library.jobs.whole.remove(&id);
        }
        began
    }

    /// `start_job` for what the app does by itself: nothing says that it runs, and it is never refused. The caller
    /// has one at a time, so the jobs of the user come in between.
    pub(super) fn start_quiet<T: Send + 'static>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<Shelf>, Ticker) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>
        + 'static,
    ) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        self.toasted += 1;
        self.queue_job(self.toasted, String::new(), shelf, work, end, window, cx);
    }

    #[expect(clippy::too_many_arguments, reason = "what `start_job` was given, kept until the job's turn")]
    fn queue_job<T: Send + 'static>(
        &mut self,
        id: usize,
        label: String,
        shelf: Arc<Shelf>,
        work: impl FnOnce(Arc<Shelf>, Ticker) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let start: Start = Box::new(move |this, stopped, window, cx| {
            if stopped {
                this.job_done(id, &shelf, Err(LibraryError::Cancelled), end, window, cx);
            } else {
                this.run_job(id, label, shelf, work, end, window, cx);
            }
        });
        self.library.jobs.waiting.push_back((id, start));
        self.next_job(window, cx);
    }

    fn next_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.library.jobs.running.is_none()
            && let Some((_, start)) = self.library.jobs.waiting.pop_front()
        {
            start(self, false, window, cx);
        }
    }

    #[expect(clippy::too_many_arguments, reason = "what `start_job` was given, kept until the job's turn")]
    fn run_job<T: Send + 'static>(
        &mut self,
        id: usize,
        label: String,
        shelf: Arc<Shelf>,
        work: impl FnOnce(Arc<Shelf>, Ticker) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ticker = Ticker::default();
        self.library.jobs.running = Some((id, label, ticker.clone()));
        self.job_ticks(id, cx);
        // What was typed while it waited is in the files it reads.
        self.flush(cx);
        let own = shelf.clone();
        let mut work = Box::pin(cx.background_executor().spawn(async move { work(own, ticker).await }));
        cx.spawn_in(window, async move |this, cx| {
            let done = loop {
                match select(&mut work, cx.background_executor().timer(BEAT)).await {
                    Either::Left((done, _)) => break done,
                    Either::Right(_) => {
                        this.update(cx, |this, cx| this.job_ticks(id, cx)).ok();
                    }
                }
            };
            this.update_in(cx, |this, window, cx| this.job_done(id, &shelf, done, end, window, cx)).ok();
        })
        .detach();
    }

    /// Its message says how far it is.
    fn job_ticks(&mut self, id: usize, cx: &mut Context<Self>) {
        let Some((_, label, ticker)) = self.library.jobs.running.as_ref().filter(|job| job.0 == id) else { return };
        let text = ticker.said(label);
        if let Some(toast) = self.toasts.iter_mut().find(|toast| toast.job == Some(id) && toast.text != text) {
            toast.text = text;
            cx.notify();
        }
    }

    /// « Stop »: the note being written is finished first. A job that waits for its turn never begins.
    pub(super) fn stop_job(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        let jobs = &mut self.library.jobs;
        if let Some((_, _, ticker)) = jobs.running.as_ref().filter(|job| job.0 == id) {
            ticker.stop();
            self.job_ticks(id, cx);
        } else if let Some(at) = jobs.waiting.iter().position(|job| job.0 == id)
            && let Some((_, start)) = jobs.waiting.remove(at)
        {
            start(self, true, window, cx);
        }
    }

    /// Stops the last job the user asked for if it waits for its turn. One that began ends as it began.
    pub(super) fn give_up_job(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.toasts.iter().filter_map(|toast| toast.job).next_back();
        if let Some(id) = last.filter(|id| self.library.jobs.waiting.iter().any(|job| job.0 == *id)) {
            self.stop_job(id, window, cx);
        }
    }

    fn job_done<T>(
        &mut self,
        id: usize,
        shelf: &Arc<Shelf>,
        done: Result<T, LibraryError>,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) -> Option<Finished>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toasts.retain(|toast| toast.job != Some(id));
        self.library.jobs.whole.remove(&id);
        cx.notify();
        // Another vault was opened: it is not told what became of this one.
        if !self.is_library(shelf) {
            return;
        }
        if self.library.jobs.running.as_ref().is_some_and(|job| job.0 == id) {
            self.library.jobs.running = None;
        }
        self.follow_library_moves(cx);
        if let Some(finished) = end(self, done, window, cx) {
            if let Some(note) = &finished.open {
                self.open(&shelf.index().vault().absolute(note), window, cx);
            }
            self.say_all(finished.tone, finished.text, finished.undo, finished.offer, cx);
        }
        self.next_job(window, cx);
    }

    /// Asks the library for something a dialog or a page waits for, off the UI thread, then tells `end`, unless
    /// another vault was opened. Dropping the task drops the question; one that writes is detached instead.
    pub(super) fn ask_library<T: Send + 'static>(
        &self,
        shelf: &Arc<Shelf>,
        window: &Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(Arc<Shelf>) -> BoxFuture<'static, Result<T, LibraryError>> + Send + 'static,
        end: impl FnOnce(&mut Shell, Result<T, LibraryError>, &mut Window, &mut Context<Shell>) + 'static,
    ) -> gpui::Task<()> {
        let (shelf, own) = (shelf.clone(), shelf.clone());
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_executor().spawn(async move { work(own).await }).await;
            this.update_in(cx, |this, window, cx| {
                if this.is_library(&shelf) {
                    end(this, done, window, cx);
                    cx.notify();
                }
            })
            .ok();
        })
    }

    /// `shelf` is still the library of the open vault: an answer from it counts.
    pub(super) fn is_library(&self, shelf: &Arc<Shelf>) -> bool {
        self.library.shelf.as_ref().is_some_and(|open| Arc::ptr_eq(open, shelf))
    }

    /// A job is under way, or the names it gave are not all taken in: a save asks where its note is now.
    pub(super) fn library_may_rename(&self) -> bool {
        self.library.jobs.running.is_some() || self.library.shelf.as_ref().is_some_and(|shelf| shelf.has_moves())
    }

    /// The job under way, for a test to stop it from another thread: the test's clock runs it in one go.
    #[cfg(test)]
    pub(super) fn job_under_way(&self) -> Option<Ticker> {
        self.library.jobs.running.as_ref().map(|(_, _, ticker)| ticker.clone())
    }
}
