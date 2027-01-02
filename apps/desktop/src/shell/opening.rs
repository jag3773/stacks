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

const ROUND: Duration = Duration::from_secs(2);
const CHECK: Duration = Duration::from_secs(30);

impl Shell {
    pub(super) fn open_index(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.load_vimrc(&root, cx);
        self.load_habits(&root, cx);
        self.indexing = Indexing::default();
        if let Some(find) = &mut self.vault_find {
            find.forget_documents();
        }
        self.library = Default::default();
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

    pub(super) fn watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (signal, seen) = (Arc::new(Signal::default()), Arc::new(Mutex::new(Look::default())));
            let settings = Arc::new(AtomicBool::new(false));
            let mut watched: Option<(Arc<VaultIndex>, Option<Watch>)> = None;
            let clock = cx.background_executor().clone();
            let (mut pause, mut check) = (ROUND, clock.now());
            loop {
                signal.wait(cx.background_executor().timer(pause)).await;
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

fn whole_look(missed: Option<usize>, took: Duration, now: Instant, check: &mut Instant) -> bool {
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

    #[test]
    fn events_do_not_bring_whole_looks_forward() {
        let start = Instant::now();
        let looks = |missed| {
            let mut check = start;
            let times = (0..300).map(|n| start + Duration::from_millis(200) * n);
            times.filter(|now| whole_look(missed, Duration::from_millis(100), *now, &mut check)).count()
        };
        assert_eq!((looks(Some(0)), looks(Some(20))), (2, 3));
        assert_eq!(looks(None), 300);
    }
}
