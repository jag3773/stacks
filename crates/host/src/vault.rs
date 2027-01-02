use std::{
    sync::{Arc, Mutex, PoisonError},
    time::UNIX_EPOCH,
};

use library::traits::{LibraryError, VaultAccess};
use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::VaultPath,
};
use store::{Expect, StoreError, relink::Relinked, vault::name_taken, walk::walk_from};

use crate::{VaultIndex, refused};

const TELLS_CASE: bool = !cfg!(any(target_os = "macos", windows));

pub struct IndexedVault {
    index: Arc<VaultIndex>,
    moves: Moves,
}

pub(crate) type Moves = Arc<Mutex<Vec<(VaultPath, VaultPath)>>>;

const MOVES: usize = 10_000;

impl IndexedVault {
    pub fn new(index: Arc<VaultIndex>) -> IndexedVault {
        IndexedVault { index, moves: Moves::default() }
    }

    pub(crate) fn moves(&self) -> Moves {
        self.moves.clone()
    }

    fn moved(&self, from: &VaultPath, to: &VaultPath) {
        let mut moves = self.moves.lock().unwrap_or_else(PoisonError::into_inner);
        if moves.len() == MOVES {
            moves.remove(0);
        }
        moves.push((from.clone(), to.clone()));
    }

    fn spelled(&self, p: &VaultPath) -> VaultPath {
        let vault = self.index.vault();
        let there = |p: &VaultPath| TELLS_CASE && vault.absolute(p).symlink_metadata().is_ok();
        if p.is_root() || there(p) || (!TELLS_CASE && self.index.read(|index| index.note(p)).is_some()) {
            return p.clone();
        }
        p.as_str().split('/').fold(VaultPath::root(), |at, part| {
            let next = at.join(part).unwrap_or_default();
            if there(&next) {
                return next;
            }
            let found = name_taken(&vault.absolute(&at), part);
            found.and_then(|found| at.join(found.file_name()?.to_str()?).ok()).unwrap_or(next)
        })
    }

    fn placed(&self, p: &VaultPath) -> VaultPath {
        self.spelled(&p.parent()).join(p.name()).unwrap_or_else(|_| p.clone())
    }

    fn tell(&self, changed: &[VaultPath]) {
        let seen: Vec<VaultPath> = changed.iter().filter(|p| !p.is_hidden()).cloned().collect();
        if !seen.is_empty() {
            self.index.write(|index| index.apply(&seen)).ok();
        }
    }

    fn change<T>(&self, p: &VaultPath, act: impl FnOnce() -> Result<T, StoreError>) -> Result<(), LibraryError> {
        let done = {
            let _held = self.index.hold();
            act()
        };
        done.map_err(refused)?;
        self.tell(std::slice::from_ref(p));
        Ok(())
    }
}

impl VaultAccess for IndexedVault {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError> {
        self.index.vault().read_text(&self.spelled(p)).map_err(refused)
    }

    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError> {
        self.index.vault().read(&self.spelled(p)).map_err(refused)
    }

    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError> {
        self.write_bytes(p, text.as_bytes())
    }

    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        let p = self.spelled(p);
        self.change(&p, || self.index.vault().write(&p, bytes))
    }

    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError> {
        let (p, vault) = (self.spelled(p), self.index.vault());
        self.change(&p, || {
            vault.stamp(&p)?;
            vault.write_expecting(&p, bytes, Expect::Content(was))
        })
    }

    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        let p = self.placed(p);
        self.change(&p, || self.index.vault().create(&p, bytes))
    }

    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let (from, to) = (self.spelled(from), self.placed(to));
        self.change(&from, || {
            self.index.vault().rename(&from, &to)?;
            self.moved(&from, &to);
            Ok(())
        })?;
        self.tell(&[to]);
        Ok(())
    }

    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let (from, to) = (self.spelled(from), self.placed(to));
        let done = self.index.renaming(|index| {
            index.refresh()?;
            let _held = self.index.hold();
            let done = index.rename_and_relink(&from, &to);
            if !self.exists(&from) && self.exists(&to) {
                self.moved(&from, &to);
            }
            done
        });
        match done {
            Ok(done) if done.failed.is_empty() => Ok(()),
            Ok(done) => Err(LibraryError::Io(left_behind(&done))),
            Err(StoreError::Index(_)) if !self.exists(&from) && self.exists(&to) => Ok(()),
            Err(e) => Err(refused(e)),
        }
    }

    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError> {
        let p = self.spelled(p);
        self.change(&p, || self.index.vault().trash(&p))
    }

    fn trash_as_read(&self, p: &VaultPath, was: &[u8]) -> Result<(), LibraryError> {
        let p = self.spelled(p);
        self.change(&p, || self.index.vault().trash_as_read(&p, was))
    }

    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
        let (folder, vault) = (self.spelled(folder), self.index.vault());
        let disk = vault.absolute(&folder);
        if !disk.is_dir() {
            return Ok(Vec::new());
        }
        let mut files = Vec::new();
        let report = walk_from(vault.root(), &folder, &disk, vault.policy(), &mut |entries| {
            files.extend(entries.into_iter().filter(|entry| !entry.folder).map(|entry| entry.path));
        });
        if let Some((_, kind)) = report.unreadable.iter().find(|(path, _)| *path == folder) {
            let e = StoreError::Io(folder, (*kind).into());
            return Err(LibraryError::Io(e.to_string()));
        }
        files.sort();
        Ok(files)
    }

    fn exists(&self, p: &VaultPath) -> bool {
        self.index.vault().absolute(&self.spelled(p)).symlink_metadata().is_ok()
    }

    fn modified_ms(&self, p: &VaultPath) -> Option<u64> {
        let time = self.index.vault().modified(&self.spelled(p)).ok()?;
        time.duration_since(UNIX_EPOCH).ok().map(|since| since.as_millis() as u64)
    }

    fn properties(&self, p: &VaultPath) -> Result<Vec<(String, PropertyValue)>, LibraryError> {
        let vault = self.index.vault();
        let known = |stamp| self.index.read(|index| index.properties_at(p, &stamp));
        if let Some(known) = vault.stamp(p).ok().and_then(known) {
            return Ok(known);
        }
        let text = self.read(p)?;
        Ok(front::properties(text.strip_prefix('\u{feff}').unwrap_or(&text)))
    }
}

fn left_behind(done: &Relinked) -> String {
    let what = tr("These notes keep the old name in their links:", "Ces notes gardent l'ancien nom dans leurs liens :");
    let notes: Vec<String> = done.failed.iter().map(|(note, e)| format!("{note} ({})", e.why())).collect();
    format!("{what} {}", notes.join(", "))
}
