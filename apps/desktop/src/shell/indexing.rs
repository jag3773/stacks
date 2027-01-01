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

const MANY: usize = 500;

pub(super) fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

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
            let alone = folders == index.folders() && !paths.iter().any(|path| is_through_link(vault, path));
            let level = listed.as_ref() == Some(&before);
            let kept = level && alone && others.iter().all(|path| had.contains(path)) && had == files(index);
            if others.is_empty() || kept {
                let row = |path: &PathBuf| {
                    let at = vault.relative(path).filter(VaultPath::is_note)?;
                    Some((path.clone(), index.listed_note(&at)))
                };
                let found = Found::Notes(look.paths.iter().filter_map(row).collect());
                let now = Listed::of(index);
                let all = alone && level && now.version.is_ours_since(&before.version);
                return Ok((found, if all { Some(now) } else { listed }));
            }
        } else {
            index.refresh()?;
        }
        let now = Listed::of(index);
        if !look.list && listed.as_ref() == Some(&now) {
            return Ok((Found::Nothing, listed));
        }
        Ok((Found::All(index.listing()), Some(now)))
    })
}

fn is_through_link(vault: &Vault, path: &VaultPath) -> bool {
    let at = vault.absolute(path);
    let mut inside = at.ancestors().take_while(|at| *at != vault.root());
    inside.any(|at| at.symlink_metadata().is_ok_and(|meta| meta.is_symlink()))
}

#[derive(Default)]
pub(super) struct Look {
    pub(super) paths: BTreeSet<PathBuf>,
    pub(super) all: bool,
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

pub(super) type Row = (PathBuf, Option<(Note, Option<io::ErrorKind>)>);

pub(super) enum Found {
    Nothing,
    Notes(Vec<Row>),
    All(Listing),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Shown {
    pub(super) names: u64,
    pub(super) texts: u64,
}

pub(super) type Recall =
    ((logic::dates::Date, Shown, std::rc::Rc<logic::obsidian::Habits>), std::rc::Rc<[recall::Recalled]>);

#[derive(Default)]
pub(super) struct Indexing {
    pub(super) index: Option<Arc<VaultIndex>>,
    pub(super) look: Look,
    looking: bool,
    pub(super) listed: Option<Listed>,
    pub(super) made: usize,
    pub(super) state: u64,
    pub(super) shown: Shown,
    pub(super) icons: u64,
    pub(super) recalled: std::cell::RefCell<Option<Recall>>,
    pub(super) read: usize,
    pub(super) documents: documents::DocumentReading,
    pub(super) took: Duration,
}

impl Shell {
    pub(super) fn closed(&self) -> bool {
        self.vault.as_ref().is_some_and(|root| self.unreadable.iter().any(|(dir, _)| dir == root))
    }

    pub(super) fn index_failed(&mut self, e: &StoreError, cx: &mut Context<Self>) {
        if let Some(root) = self.vault.clone().filter(|_| e.path().is_some_and(VaultPath::is_root)) {
            self.indexing.listed = None;
            self.unreadable = vec![(root, opening::kind_of(e))];
            self.sync(Vec::new(), Vec::new(), Vec::new(), cx);
            return cx.notify();
        }
        let what = tr("The notes could not be looked at again", "Les notes n'ont pas pu être relues");
        self.say(Tone::Failed, logic::lang::colon(what, e.why()), cx);
    }

    pub(super) fn touched(&mut self, path: &Path) {
        self.indexing.made += 1;
        self.indexing.look.add(path.to_path_buf());
    }

    pub(super) fn rescan(&mut self, cx: &mut Context<Self>) {
        self.indexing.look.join(Look { all: true, list: true, ..Look::default() });
        self.look(cx);
    }

    pub(super) fn look(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        if self.indexing.looking || self.scanning || self.indexing.look.is_empty() {
            return;
        }
        self.indexing.looking = true;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, _| {
                    if !this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                        return None;
                    }
                    this.indexing.looking = !this.indexing.look.is_empty();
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
                let clock = cx.background_executor().clone();
                let (found, look, took, icons) = cx
                    .background_executor()
                    .spawn(async move {
                        let start = clock.now();
                        let found = take_in(&work, &look, listed);
                        let took = look.all.then(|| clock.now() - start);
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

    pub(super) fn found(&mut self, found: Found, listed: Option<Listed>, made: usize, cx: &mut Context<Self>) {
        match found {
            Found::Nothing => return,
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
                self.health_stale = true;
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

        fn look(&mut self, names: &[&str]) -> Found {
            let root = self.index.vault().root();
            let look = Look { paths: names.iter().map(|name| root.join(name)).collect(), ..Look::default() };
            let (found, listed) = take_in(&self.index, &look, self.listed.clone()).unwrap();
            self.listed = listed;
            found
        }
    }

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
        fs::write(lab.root.join("b.txt"), "b\n").unwrap();
        assert!(matches!(lab.look(&["b.txt"]), Found::All(_)));
        fs::remove_file(lab.root.join("log.txt")).unwrap();
        assert!(matches!(lab.look(&["log.txt"]), Found::All(all) if all.files.len() == 1));
    }

    #[test]
    fn a_folder_told_after_its_note_reaches_the_lists() {
        let mut lab = Lab::new("folder-after");
        fs::create_dir(lab.root.join("dir")).unwrap();
        fs::write(lab.root.join("dir/b.md"), "b\n").unwrap();
        fs::write(lab.root.join("dir/c.txt"), "c\n").unwrap();
        assert!(matches!(lab.look(&["dir/b.md"]), Found::Notes(_)));
        assert!(matches!(lab.look(&["dir"]), Found::All(all) if all.folders.len() == 1 && all.files.len() == 2));
        fs::remove_dir_all(lab.root.join("dir")).unwrap();
        assert!(matches!(lab.look(&["dir/b.md"]), Found::Notes(_)));
        assert!(matches!(lab.look(&["dir/c.txt"]), Found::All(all) if all.folders.is_empty() && all.files.len() == 1));
    }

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
