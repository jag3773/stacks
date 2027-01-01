//! Opening a vault: its index at once if it was read before, what changed since next, then the watch on what
//! other programs change. Nothing of it is on the UI thread.

use std::{
    io,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use super::*;
use ::library::settings::SETTINGS_PATH;
use host::VaultIndex;
use indexing::{Found, Indexing, Listed, Look, lock};
use platform::signal::Signal;
use store::{
    StoreError, Vault, VaultPath,
    watch::{self, Seen, Watch},
};

/// Between two looks at a vault the system does not watch, and two checks of the task for another vault.
const ROUND: Duration = Duration::from_secs(2);
/// Between two whole looks at a vault that is watched: an event may have been lost.
const CHECK: Duration = Duration::from_secs(30);

impl Shell {
    /// Opens the index of the vault. The lists show what it knew at once, then what changed since.
    pub(super) fn open_index(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.load_vimrc(&root, cx);
        self.load_habits(&root, cx);
        self.indexing = Indexing::default();
        if let Some(find) = &mut self.vault_find {
            find.forget_documents();
        }
        self.library = Default::default();
        // What a message or a dialog would do is about the files of the vault that was left.
        self.toasts.retain(|toast| toast.job.is_none() && toast.undo.is_none() && toast.offer.is_none());
        self.dialog = None;
        self.scanning = true;
        cx.spawn(async move |this, cx| {
            let folder = root.clone();
            let opened = cx.background_executor().spawn(async move {
                let index = VaultIndex::open(&folder)?;
                let known = index.write(|index| Ok::<_, StoreError>(index.is_built()?.then(|| index.listing())))?;
                Ok::<_, StoreError>((Arc::new(index), known))
            });
            let opened = opened.await;
            let index = this.update(cx, |this, cx| {
                let current = this.vault.as_ref() == Some(&root);
                match opened {
                    Ok((index, known)) if current => {
                        this.indexing.index = Some(index.clone());
                        if let Some(known) = known {
                            this.show_first(known, cx);
                        }
                        Some(index)
                    }
                    Err(e) if current => {
                        this.scanning = false;
                        this.unreadable = vec![(root.clone(), kind_of(&e))];
                        let what = tr("The vault cannot be read", "Le coffre ne peut pas être lu");
                        this.say(Tone::Failed, logic::lang::colon(what, e.why()), cx);
                        None
                    }
                    _ => None,
                }
            });
            let Ok(Some(index)) = index else { return };
            let read = Arc::new(AtomicUsize::new(0));
            Shell::show_progress(this.clone(), index.clone(), read.clone(), cx);
            let work = index.clone();
            let listing = cx.background_executor().spawn(async move {
                work.catch_up_with(&mut |progress| read.store(progress.reparsed as usize, Ordering::Relaxed))?;
                Ok::<_, StoreError>(work.write(|index| (Listed::of(index), index.listing())))
            });
            let made = this.update(cx, |this, _| this.indexing.made).unwrap_or(0);
            let listing = listing.await;
            this.update(cx, |this, cx| {
                if !this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                    return;
                }
                this.scanning = false;
                match listing {
                    Ok((listed, listing)) => {
                        this.found(Found::All(listing), Some(listed), made, cx);
                        this.follow_library(cx);
                    }
                    Err(e) => this.index_failed(&e, cx),
                }
                this.count_notes();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// While the vault is read for the first time, the panel says how far it is.
    fn show_progress(
        this: gpui::WeakEntity<Self>,
        index: Arc<VaultIndex>,
        read: Arc<AtomicUsize>,
        cx: &mut gpui::AsyncApp,
    ) {
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(150)).await;
                let going = this.update(cx, |this, cx| {
                    let open = this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index));
                    let read = read.load(Ordering::Relaxed);
                    if this.scanning && read != std::mem::replace(&mut this.indexing.read, read) {
                        cx.notify();
                    }
                    open && this.scanning
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Follows what other programs change in the vault. The system says which files changed; a whole look
    /// still happens now and then, in case it lost an event, and often when it watches nothing (a network
    /// folder, its limit reached). Tests install no watcher: their clock is simulated.
    // ponytail: the whole look never takes more than 0.5 % of a core: a big vault is looked at less often.
    pub(super) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (signal, seen) = (Arc::new(Signal::default()), Arc::new(Mutex::new(Look::default())));
            // The library's settings changed: they are not in the index.
            let settings = Arc::new(AtomicBool::new(false));
            let mut watched: Option<(Arc<VaultIndex>, Option<Watch>)> = None;
            let clock = cx.background_executor().clone();
            let (mut pause, mut check) = (ROUND, clock.now());
            loop {
                signal.wait(cx.background_executor().timer(pause)).await;
                // A vault still being read for the first time is left alone: a second reading beside it would
                // cost its time twice.
                let Ok((index, took)) = this
                    .update(cx, |this, _| (this.indexing.index.clone().filter(|_| !this.scanning), this.indexing.took))
                else {
                    return;
                };
                let Some(index) = index else { continue };
                if !watched.as_ref().is_some_and(|(known, _)| Arc::ptr_eq(known, &index)) {
                    drop(watched.take());
                    *lock(&seen) = Look::default();
                    let (work, signal, seen, changed) = (index.clone(), signal.clone(), seen.clone(), settings.clone());
                    let tell = move |what| {
                        match what {
                            Seen::Paths(paths) => {
                                let (settings, others): (Vec<_>, Vec<_>) =
                                    paths.iter().partition(|path| path.as_str() == SETTINGS_PATH);
                                if !settings.is_empty() {
                                    changed.store(true, Ordering::Relaxed);
                                }
                                let mut look = lock(&seen);
                                others.into_iter().for_each(|path| look.add(work.vault().absolute(path)));
                            }
                            Seen::Lost => lock(&seen).all = true,
                        }
                        signal.raise();
                    };
                    let vault = index.vault().clone();
                    let watch = match cfg!(test) {
                        true => None,
                        false => cx.background_executor().spawn(async move { watch_vault(&vault, tell) }).await,
                    };
                    watched = Some((index, watch));
                    // What changed between the first reading and the watch.
                    check = clock.now();
                }
                let missed = watched.as_ref().and_then(|(_, watch)| watch.as_ref().map(Watch::missed));
                pause = if missed == Some(0) { ROUND } else { ROUND.max(took * 200) };
                let mut look = std::mem::take(&mut *lock(&seen));
                look.all |= whole_look(missed, took, clock.now(), &mut check);
                let settings = settings.swap(false, Ordering::Relaxed) || look.all;
                if look.is_empty() && !settings {
                    continue;
                }
                let told = this.update(cx, |this, cx| {
                    if settings {
                        this.follow_library(cx);
                    }
                    this.indexing.look.join(look);
                    this.look(cx);
                });
                if told.is_err() {
                    return;
                }
            }
        })
        .detach();
    }
}

/// Whether the whole vault is looked at now; `check` is then when it is again. `missed` counts the folders the
/// system does not watch, `None` when it watches nothing: an event says nothing of those, so it does not bring the
/// next whole look forward, or a program that keeps writing one file would have the vault read without a stop.
fn whole_look(missed: Option<usize>, took: Duration, now: Instant, check: &mut Instant) -> bool {
    // Nothing is watched: only the pause between two looks wakes this up.
    if missed.is_some() && now < *check {
        return false;
    }
    *check = now + if missed == Some(0) { CHECK } else { ROUND }.max(took * 200);
    true
}

fn watch_vault(vault: &Vault, tell: impl Fn(Seen) + Send + 'static) -> Option<Watch> {
    let settings = VaultPath::new(SETTINGS_PATH).ok();
    watch::watch(vault, settings.as_slice(), tell)
}

/// What the lists say of a vault that could not be opened.
pub(super) fn kind_of(e: &StoreError) -> io::ErrorKind {
    match e {
        StoreError::Denied(_) => io::ErrorKind::PermissionDenied,
        StoreError::NotFound(_) => io::ErrorKind::NotFound,
        StoreError::Io(_, e) => e.kind(),
        _ => io::ErrorKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program writes a file five times a second for a minute, in a vault that takes 100 ms to look at.
    #[test]
    fn events_do_not_bring_whole_looks_forward() {
        let start = Instant::now();
        let looks = |missed| {
            let mut check = start;
            let times = (0..300).map(|n| start + Duration::from_millis(200) * n);
            times.filter(|now| whole_look(missed, Duration::from_millis(100), *now, &mut check)).count()
        };
        // Every folder watched, then some refused: at 0, 30 s, then at 0, 20 and 40 s.
        assert_eq!((looks(Some(0)), looks(Some(20))), (2, 3));
        // Nothing watched: each time the pause ends.
        assert_eq!(looks(None), 300);
    }
}
