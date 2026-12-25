//! The index of the open vault (`store::Index`) as the window uses it: told what the app writes and what the
//! watcher sees, off the UI thread, and read back into the lists (`library.rs`). `opening.rs` opens it.

use std::{
    collections::BTreeSet,
    io,
    sync::{Mutex, MutexGuard},
};

use super::*;
use store::{Index, StoreError, Vault, VaultPath, index::Listing};

/// Paths told one by one; past that many, the whole vault is looked at.
const MANY: usize = 500;

/// Two connections to the index, each used by one thread at a time and never by the UI thread: a search does
/// not wait for a refresh.
pub(super) struct VaultIndex {
    pub(super) vault: Vault,
    writer: Mutex<Index>,
    reader: Mutex<Index>,
    /// Held while files change name: a note saved meanwhile waits for its new one (`renames.rs`).
    pub(super) gate: Mutex<()>,
}

pub(super) fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

impl VaultIndex {
    pub(super) fn open(root: &Path) -> Result<VaultIndex, StoreError> {
        let vault = Vault::open(root)?;
        let both = |dir: &Path| Ok((Index::attach(&vault, dir)?, Index::attach(&vault, dir)?));
        // Without a cache folder the app still works: the index is made again at each launch.
        let (writer, reader) = both(&config::cache_dir()).or_else(|_: StoreError| {
            both(&std::env::temp_dir().join(format!("stacks-index-{}", std::process::id())))
        })?;
        Ok(VaultIndex { vault, writer: Mutex::new(writer), reader: Mutex::new(reader), gate: Mutex::default() })
    }

    /// Off the UI thread only: a refresh may hold it for long.
    pub(super) fn write<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        act(&mut lock(&self.writer))
    }

    /// Off the UI thread only.
    pub(super) fn read<T>(&self, act: impl FnOnce(&Index) -> T) -> T {
        act(&lock(&self.reader))
    }

    pub(super) fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.gate)
    }

    /// The index takes in what `look` says, and answers with what the lists must follow.
    fn take_in(&self, look: &Look) -> Result<Found, StoreError> {
        self.write(|index| {
            if !look.all {
                let paths: Vec<VaultPath> = look.paths.iter().filter_map(|path| self.vault.relative(path)).collect();
                index.apply(&paths)?;
                if paths.iter().all(|path| path.is_note()) {
                    let row = |path: &PathBuf| Some((path.clone(), index.listed_note(&self.vault.relative(path)?)));
                    return Ok(Found::Notes(look.paths.iter().filter_map(row).collect()));
                }
                return Ok(Found::All(index.listing()));
            }
            let before = (index.writes(), index.report().unreadable.clone());
            index.refresh()?;
            let same = before == (index.writes(), index.report().unreadable.clone());
            Ok(if same && !look.list { Found::Nothing } else { Found::All(index.listing()) })
        })
    }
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

/// The index of the open vault and what is asked of it.
#[derive(Default)]
pub(super) struct Indexing {
    /// `None` until it is open, and when it cannot be.
    pub(super) index: Option<Arc<VaultIndex>>,
    pub(super) look: Look,
    looking: bool,
    /// Counts the changes the app made to its lists: a listing read before one of them is not shown.
    pub(super) made: usize,
    /// Counts what the index took in: an answer read before is out of date.
    pub(super) state: u64,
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
            self.unreadable = vec![(root, opening::kind_of(e))];
            self.sync(Vec::new(), Vec::new(), Vec::new(), cx);
            return cx.notify();
        }
        let what = tr("The notes could not be looked at again", "Les notes n'ont pas pu être relues");
        self.say(Tone::Failed, format!("{what} : {}", e.why()), cx);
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
                    this.indexing.looking.then(|| (std::mem::take(&mut this.indexing.look), this.indexing.made))
                });
                let Ok(Some((look, made))) = next else { return };
                let work = index.clone();
                let (found, took) = cx
                    .background_executor()
                    .spawn(async move {
                        let start = Instant::now();
                        (work.take_in(&look), look.all.then(|| start.elapsed()))
                    })
                    .await;
                let current = this.update(cx, |this, cx| {
                    if !this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                        return false;
                    }
                    this.indexing.took = took.unwrap_or(this.indexing.took);
                    match found {
                        Ok(found) => this.found(found, made, cx),
                        Err(e) => this.index_failed(&e, cx),
                    }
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
    pub(super) fn found(&mut self, found: Found, made: usize, cx: &mut Context<Self>) {
        match found {
            Found::Nothing => return,
            // The app changed its lists since: this one is already old, it is read again.
            Found::All(_) if made != self.indexing.made => {
                self.indexing.look.list = true;
                self.indexing.look.all = true;
            }
            Found::All(listing) => {
                self.unreadable = listing.unread;
                self.sync(listing.notes, listing.folders, listing.files, cx);
            }
            Found::Notes(rows) => {
                let mut renamed = false;
                for (path, row) in rows {
                    // Written again since: the next look has it.
                    if !self.indexing.look.paths.contains(&path) {
                        renamed |= self.follow_note(&path, row);
                    }
                }
                if renamed {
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
