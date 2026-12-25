//! The index of the open vault (`host::VaultIndex`, which the library shares) as the window uses it: told what the app writes and what the
//! watcher sees, off the UI thread, and read back into the lists (`library.rs`). `opening.rs` opens it.

use std::{
    collections::BTreeSet,
    io,
    sync::{Mutex, MutexGuard},
};

use super::*;
use host::VaultIndex;
use store::{
    Index, StoreError, VaultPath,
    index::{Listing, Version},
};

/// Paths told one by one; past that many, the whole vault is looked at.
const MANY: usize = 500;

pub(super) fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the lists were made from: the state of the index, and what the last look at the vault could not read.
#[derive(Clone, PartialEq)]
pub(super) struct Listed {
    version: Version,
    unreadable: Vec<(VaultPath, io::ErrorKind)>,
}

impl Listed {
    pub(super) fn of(index: &Index) -> Listed {
        Listed { version: index.version(), unreadable: index.report().unreadable.clone() }
    }
}

/// The index takes in what `look` says, and answers with what the lists must follow.
/// `listed` is the state the lists show, and the one they will comes with the answer: the library and the other
/// copies of the app write in the same index, so what changed during this look is not all.
fn take_in(shared: &VaultIndex, look: &Look, listed: Option<Listed>) -> Result<(Found, Option<Listed>), StoreError> {
    let vault = shared.vault();
    shared.write(|index| {
        if !look.all {
            let paths: Vec<VaultPath> = look.paths.iter().filter_map(|path| vault.relative(path)).collect();
            let before = Listed::of(index);
            index.apply(&paths)?;
            if paths.iter().all(|path| path.is_note()) {
                let row = |path: &PathBuf| Some((path.clone(), index.listed_note(&vault.relative(path)?)));
                let found = Found::Notes(look.paths.iter().filter_map(row).collect());
                // These notes are then all that the lists lacked.
                let now = Listed::of(index);
                let all = listed.as_ref() == Some(&before) && now.version.is_ours_since(&before.version);
                return Ok((found, if all { Some(now) } else { listed }));
            }
        } else {
            index.refresh()?;
        }
        // Before the listing: what another process writes during it is listed twice rather than never.
        let now = Listed::of(index);
        if look.all && !look.list && listed.as_ref() == Some(&now) {
            return Ok((Found::Nothing, listed));
        }
        Ok((Found::All(index.listing()), Some(now)))
    })
}

/// What the index must look at again.
#[derive(Default)]
pub(super) struct Look {
    pub(super) paths: BTreeSet<PathBuf>,
    pub(super) all: bool,
    /// The lists are read again even if nothing changed: they were changed by hand.
    pub(super) list: bool,
}

impl Look {
    pub(super) fn add(&mut self, path: PathBuf) {
        self.paths.insert(path);
        if self.paths.len() > MANY {
            self.paths.clear();
            self.all = true;
        }
    }

    pub(super) fn join(&mut self, other: Look) {
        (self.all, self.list) = (self.all || other.all, self.list || other.list);
        other.paths.into_iter().for_each(|path| self.add(path));
    }

    pub(super) fn is_empty(&self) -> bool {
        !self.all && !self.list && self.paths.is_empty()
    }
}

/// A note as the index knows it, and why it could not be read, if so; `None` when it is gone.
pub(super) type Row = (PathBuf, Option<(Note, Option<io::ErrorKind>)>);

pub(super) enum Found {
    Nothing,
    Notes(Vec<Row>),
    All(Listing),
}

/// What the rows of the panel are made from, as two counts: comparing them costs nothing, however many notes there
/// are. Both move with the lists, in `library.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Shown {
    /// The notes, folders and files there are, and their names.
    pub(super) names: u64,
    /// The tags, links and aliases of the notes, and which is the most recent.
    pub(super) texts: u64,
}

/// The notes to read again, for a day, these lists and these settings of the vault.
pub(super) type Recall =
    ((logic::dates::Date, Shown, std::rc::Rc<logic::obsidian::Habits>), std::rc::Rc<[recall::Recalled]>);

/// The index of the open vault and what is asked of it.
#[derive(Default)]
pub(super) struct Indexing {
    /// `None` until it is open, and when it cannot be.
    pub(super) index: Option<Arc<VaultIndex>>,
    pub(super) look: Look,
    looking: bool,
    pub(super) listed: Option<Listed>,
    /// Counts the changes the app made to its lists: a listing read before one of them is not shown.
    pub(super) made: usize,
    /// Counts what the index took in: an answer read before is out of date.
    pub(super) state: u64,
    /// Counts the changes the rows of the panel depend on.
    pub(super) shown: Shown,
    /// Counts the changes the app made to the icons: a file read before one of them is not shown.
    pub(super) icons: u64,
    /// What the empty page last brought back, and what it was drawn from (`Shell::recalled`).
    pub(super) recalled: std::cell::RefCell<Option<Recall>>,
    /// Notes read so far by the first reading of the vault.
    pub(super) read: usize,
    /// How long the last whole look took: a vault slow to look at is looked at less often.
    pub(super) took: Duration,
}

impl Shell {
    /// The vault itself could not be read at the last look.
    pub(super) fn closed(&self) -> bool {
        self.vault.as_ref().is_some_and(|root| self.unreadable.iter().any(|(dir, _)| dir == root))
    }

    pub(super) fn index_failed(&mut self, e: &StoreError, cx: &mut Context<Self>) {
        // The whole vault: the panel says it for as long as it lasts, and lists nothing that cannot be opened. The
        // index keeps what it knows.
        if let Some(root) = self.vault.clone().filter(|_| e.path().is_some_and(VaultPath::is_root)) {
            self.indexing.listed = None;
            self.unreadable = vec![(root, opening::kind_of(e))];
            self.sync(Vec::new(), Vec::new(), Vec::new(), cx);
            return cx.notify();
        }
        let what = tr("The notes could not be looked at again", "Les notes n'ont pas pu être relues");
        self.say(Tone::Failed, logic::lang::colon(what, e.why()), cx);
    }

    /// The app wrote, moved or removed this file: its lists already know, the index will (`look`).
    pub(super) fn touched(&mut self, path: &Path) {
        self.indexing.made += 1;
        self.indexing.look.add(path.to_path_buf());
    }

    /// The whole vault is looked at again, and the lists with it.
    pub(super) fn rescan(&mut self, cx: &mut Context<Self>) {
        self.indexing.look.join(Look { all: true, list: true, ..Look::default() });
        self.look(cx);
    }

    /// Has the index take in what waits, off the UI thread, one look at a time.
    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        if self.indexing.looking || self.scanning || self.indexing.look.is_empty() {
            return;
        }
        self.indexing.looking = true;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    // Another vault was opened: its own looks are not this task's.
                    if !this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                        return None;
                    }
                    this.indexing.looking = !this.indexing.look.is_empty();
                    // Given back, the whole vault is listed again, even if nothing changed in it.
                    if this.indexing.looking && this.closed() {
                        this.indexing.look.join(Look { all: true, list: true, ..Look::default() });
                    }
                    let indexing = &mut this.indexing;
                    let next = || {
                        let look = std::mem::take(&mut indexing.look);
                        (look, indexing.made, indexing.icons, indexing.listed.clone())
                    };
                    indexing.looking.then(next)
                });
                let Ok(Some((look, made, given, listed))) = next else { return };
                let work = index.clone();
                let (found, look, took, icons) = cx
                    .background_executor()
                    .spawn(async move {
                        let start = Instant::now();
                        let found = take_in(&work, &look, listed);
                        let took = look.all.then(|| start.elapsed());
                        // A sync or an agent may have changed them.
                        let icons = look.all.then(|| vault::load_icons(work.vault().root()).ok()).flatten();
                        (found, look, took, icons)
                    })
                    .await;
                let current = this.update(cx, |this, cx| {
                    if !this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                        return false;
                    }
                    this.indexing.took = took.unwrap_or(this.indexing.took);
                    if let Some(icons) = icons.filter(|icons| given == this.indexing.icons && *icons != this.icons) {
                        this.icons = icons;
                        cx.notify();
                    }
                    match found {
                        Ok((found, listed)) => this.found(found, listed, made, cx),
                        Err(e) => this.index_failed(&e, cx),
                    }
                    this.automation_saw(look);
                    true
                });
                if !current.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// The lists follow what the index found.
    pub(super) fn found(&mut self, found: Found, listed: Option<Listed>, made: usize, cx: &mut Context<Self>) {
        match found {
            Found::Nothing => return,
            // The app changed its lists since: this one is already old, it is read again.
            Found::All(_) if made != self.indexing.made => {
                self.indexing.look.list = true;
                self.indexing.look.all = true;
            }
            Found::All(listing) => {
                self.indexing.listed = listed;
                self.unreadable = listing.unread;
                self.sync(listing.notes, listing.folders, listing.files, cx);
            }
            Found::Notes(rows) => {
                self.indexing.listed = listed;
                // Written again since: the next look has it.
                let rows = rows.into_iter().filter(|(path, _)| !self.indexing.look.paths.contains(path)).collect();
                if self.follow_notes(rows) {
                    self.push_names(cx);
                }
                self.refresh_graph(cx);
                self.refresh_health(cx);
                self.reread_panes(cx);
            }
        }
        self.indexing.state += 1;
        cx.notify();
        self.look(cx);
    }
}
