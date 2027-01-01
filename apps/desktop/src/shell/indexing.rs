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
    Index, StoreError, Vault, VaultPath,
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
            let others: Vec<&VaultPath> = paths.iter().filter(|path| !path.is_note()).collect();
            let files = |index: &Index| -> BTreeSet<VaultPath> {
                let asked = if others.is_empty() { Vec::new() } else { index.files() };
                asked.into_iter().map(|file| file.path).collect()
            };
            let (before, folders, had) = (Listed::of(index), index.folders(), files(index));
            index.apply(&paths)?;
            // Nothing else was taken in with them: a folder that came or went brings what it holds, a link the
            // whole vault.
            let alone = folders == index.folders() && !paths.iter().any(|path| is_through_link(vault, path));
            // The lists had all there was before.
            let level = listed.as_ref() == Some(&before);
            // Files that are no notes, there before and still there: the lists say their names, which did not move.
            let kept = level && alone && others.iter().all(|path| had.contains(path)) && had == files(index);
            if others.is_empty() || kept {
                let row = |path: &PathBuf| {
                    let at = vault.relative(path).filter(VaultPath::is_note)?;
                    Some((path.clone(), index.listed_note(&at)))
                };
                let found = Found::Notes(look.paths.iter().filter_map(row).collect());
                // These notes are then all that the lists lacked.
                let now = Listed::of(index);
                let all = alone && level && now.version.is_ours_since(&before.version);
                return Ok((found, if all { Some(now) } else { listed }));
            }
        } else {
            index.refresh()?;
        }
        // Before the listing: what another process writes during it is listed twice rather than never.
        let now = Listed::of(index);
        if !look.list && listed.as_ref() == Some(&now) {
            return Ok((Found::Nothing, listed));
        }
        Ok((Found::All(index.listing()), Some(now)))
    })
}

/// The file, or a folder it is in, is a link.
fn is_through_link(vault: &Vault, path: &VaultPath) -> bool {
    let at = vault.absolute(path);
    let mut inside = at.ancestors().take_while(|at| *at != vault.root());
    inside.any(|at| at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()))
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
    /// The documents, whose text has its own database.
    pub(super) documents: documents::DocumentReading,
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
                // The pause this sets is counted on the same clock (`watch`), which tests move by hand.
                let clock = cx.background_executor().clone();
                let (found, look, took, icons) = cx
                    .background_executor()
                    .spawn(async move {
                        let start = clock.now();
                        let found = take_in(&work, &look, listed);
                        let took = look.all.then(|| clock.now() - start);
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
                // The health page tells the size of the files too.
                self.health_stale = true;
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
        self.read_documents(cx);
        cx.notify();
        self.look(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Lab {
        root: PathBuf,
        index: VaultIndex,
        listed: Option<Listed>,
        _home: platform::scratch::TempDir,
    }

    impl Lab {
        /// A vault with a note and a file, its lists up to date.
        fn new(name: &str) -> Lab {
            let home = platform::scratch::TempDir::new(name);
            let root = home.join("vault");
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("a.md"), "# a\n").unwrap();
            fs::write(root.join("log.txt"), "1\n").unwrap();
            let index = VaultIndex::open_in(&root, &home.join("cache")).unwrap();
            index.catch_up().unwrap();
            let listed = Some(index.write(|index| Listed::of(index)));
            Lab { root, index, listed, _home: home }
        }

        /// What the lists follow once these names were told of.
        fn look(&mut self, names: &[&str]) -> Found {
            let root = self.index.vault().root();
            let look = Look { paths: names.iter().map(|name| root.join(name)).collect(), ..Look::default() };
            let (found, listed) = take_in(&self.index, &look, self.listed.clone()).unwrap();
            self.listed = listed;
            found
        }
    }

    /// A program that writes its journal in the vault, or a file that comes and goes, moves no list.
    #[test]
    fn a_change_that_shows_nothing_does_not_list_the_vault_again() {
        let mut lab = Lab::new("shows-nothing");
        assert!(matches!(lab.look(&["x.swp"]), Found::Nothing));
        fs::write(lab.root.join("log.txt"), "1\n2\n").unwrap();
        assert!(matches!(lab.look(&["log.txt"]), Found::Notes(rows) if rows.is_empty()));
        fs::write(lab.root.join("log.txt"), "1\n2\n3\n").unwrap();
        fs::write(lab.root.join("a.md"), "# a\n\nsuite\n").unwrap();
        assert!(matches!(lab.look(&["a.md", "log.txt"]), Found::Notes(rows) if rows.len() == 1));
        assert!(matches!(lab.look(&["x.swp"]), Found::Nothing), "the lists have all of it");
        // One that comes, or that goes, does.
        fs::write(lab.root.join("b.txt"), "b\n").unwrap();
        assert!(matches!(lab.look(&["b.txt"]), Found::All(_)));
        fs::remove_file(lab.root.join("log.txt")).unwrap();
        assert!(matches!(lab.look(&["log.txt"]), Found::All(all) if all.files.len() == 1));
    }

    /// The watcher may tell of a note before its folder: the index then has both, and the lists only the note.
    #[test]
    fn a_folder_told_after_its_note_reaches_the_lists() {
        let mut lab = Lab::new("folder-after");
        fs::create_dir(lab.root.join("dir")).unwrap();
        fs::write(lab.root.join("dir/b.md"), "b\n").unwrap();
        fs::write(lab.root.join("dir/c.txt"), "c\n").unwrap();
        assert!(matches!(lab.look(&["dir/b.md"]), Found::Notes(_)));
        assert!(matches!(lab.look(&["dir"]), Found::All(all) if all.folders.len() == 1 && all.files.len() == 2));
        // Gone, and told of by its note alone.
        fs::remove_dir_all(lab.root.join("dir")).unwrap();
        assert!(matches!(lab.look(&["dir/b.md"]), Found::Notes(_)));
        assert!(matches!(lab.look(&["dir/c.txt"]), Found::All(all) if all.folders.is_empty() && all.files.len() == 1));
    }

    /// What is behind a link to a folder has the whole vault looked at: other changes come with it.
    #[cfg(unix)]
    #[test]
    fn a_look_through_a_link_leaves_the_lists_behind() {
        let mut lab = Lab::new("through-link");
        let out = lab.root.with_file_name("out");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("d.md"), "d\n").unwrap();
        std::os::unix::fs::symlink(&out, lab.root.join("link")).unwrap();
        assert!(matches!(lab.look(&["link"]), Found::All(_)));
        fs::write(out.join("d.md"), "d2 d2\n").unwrap();
        fs::write(lab.root.join("new.txt"), "n\n").unwrap();
        assert!(matches!(lab.look(&["link/d.md"]), Found::Notes(_)));
        assert!(matches!(lab.look(&["new.txt"]), Found::All(all) if all.files.len() == 2));
    }
}
