//! A vault in memory, on a disk that ignores case and accent encoding, as macOS's does.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard},
};

use library::{
    links::rewrite_links,
    traits::{LibraryError, VaultAccess},
};
use logic::path::VaultPath;

/// What a vault is asked to do, to make it fail there. `Write` covers texts and bytes, `Rename` both
/// renames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Read,
    Write,
    Create,
    Rename,
    Trash,
    List,
}

#[derive(Clone)]
struct File {
    /// The name as the disk spells it.
    path: VaultPath,
    bytes: Vec<u8>,
    modified_ms: u64,
}

struct Failure {
    op: Op,
    /// Any path when `None`.
    path: Option<VaultPath>,
    error: LibraryError,
    once: bool,
}

#[derive(Default)]
struct State {
    /// By `VaultPath::fold_key`: two names that differ by case are one file.
    files: BTreeMap<String, File>,
    trash: Vec<(VaultPath, Vec<u8>)>,
    failures: Vec<Failure>,
    log: Vec<(Op, VaultPath)>,
    now_ms: u64,
}

impl State {
    /// Fails if the test asked for it; otherwise notes a change to the vault in the log.
    fn begin(&mut self, op: Op, path: &VaultPath) -> Result<(), LibraryError> {
        let fails = |f: &Failure| f.op == op && f.path.as_ref().is_none_or(|p| p.fold_key() == path.fold_key());
        if let Some(at) = self.failures.iter().position(fails) {
            let error = self.failures[at].error.clone();
            if self.failures[at].once {
                self.failures.remove(at);
            }
            return Err(error);
        }
        if !matches!(op, Op::Read | Op::List) {
            self.log.push((op, path.clone()));
        }
        Ok(())
    }

    fn file(&self, p: &VaultPath) -> Result<&File, LibraryError> {
        self.files.get(&p.fold_key()).ok_or_else(|| LibraryError::NotFound(p.clone()))
    }

    fn is_folder(&self, p: &VaultPath) -> bool {
        let inside = format!("{}/", p.fold_key());
        p.is_root() || self.files.range(inside.clone()..).next().is_some_and(|(key, _)| key.starts_with(&inside))
    }

    /// A folder has this name, or a file stands where one of its folders must be.
    fn blocked(&self, p: &VaultPath) -> bool {
        let mut parent = p.parent();
        while !parent.is_root() {
            if self.files.contains_key(&parent.fold_key()) {
                return true;
            }
            parent = parent.parent();
        }
        self.is_folder(p)
    }

    fn put(&mut self, p: &VaultPath, bytes: &[u8]) {
        self.now_ms += 1;
        let (key, modified_ms) = (p.fold_key(), self.now_ms);
        // An existing file keeps the spelling of its name.
        let path = self.files.get(&key).map_or_else(|| p.clone(), |f| f.path.clone());
        self.files.insert(key, File { path, bytes: bytes.to_vec(), modified_ms });
    }

    fn rename(&mut self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let mut file = self.file(from)?.clone();
        let same_file = from.fold_key() == to.fold_key();
        if !same_file && (self.files.contains_key(&to.fold_key()) || self.blocked(to)) {
            return Err(LibraryError::NameTaken(to.clone()));
        }
        self.files.remove(&from.fold_key());
        file.path = to.clone();
        self.files.insert(to.fold_key(), file);
        Ok(())
    }
}

/// A vault in memory. Every change moves its clock on by a millisecond, so a later write has a later
/// time. The methods below are the test's own hand on the disk: they never fail and are not logged.
#[derive(Default)]
pub struct MemoryVault {
    state: Mutex<State>,
}

impl MemoryVault {
    pub fn new() -> MemoryVault {
        MemoryVault::default()
    }

    /// A vault that holds these files, hidden ones included.
    pub fn with(files: &[(&str, &str)]) -> MemoryVault {
        let vault = MemoryVault::new();
        for (path, text) in files {
            vault.put(path, text);
        }
        vault
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Writes a file as another program would.
    pub fn put(&self, path: &str, content: impl AsRef<[u8]>) {
        self.state().put(&VaultPath::new(path).unwrap(), content.as_ref());
    }

    /// Removes a file as another program would, without the trash.
    pub fn remove(&self, path: &str) {
        self.state().files.remove(&VaultPath::new(path).unwrap().fold_key());
    }

    /// The text of a file, `None` when there is no such file.
    pub fn text(&self, path: &str) -> Option<String> {
        let bytes = self.state().file(&VaultPath::new(path).unwrap()).ok()?.bytes.clone();
        Some(String::from_utf8(bytes).unwrap())
    }

    /// Every file as the disk spells it, hidden ones included, in path order.
    pub fn paths(&self) -> Vec<String> {
        let mut paths: Vec<String> = self.state().files.values().map(|f| f.path.to_string()).collect();
        paths.sort();
        paths
    }

    /// The files sent to the trash, in order, by the path they had.
    pub fn trashed(&self) -> Vec<String> {
        self.state().trash.iter().map(|(path, _)| path.to_string()).collect()
    }

    /// Every change the library made or started, in order.
    pub fn log(&self) -> Vec<(Op, String)> {
        self.state().log.iter().map(|(op, path)| (*op, path.to_string())).collect()
    }

    pub fn set_modified(&self, path: &str, ms: u64) {
        if let Some(file) = self.state().files.get_mut(&VaultPath::new(path).unwrap().fold_key()) {
            file.modified_ms = ms;
        }
    }

    /// From now on `op` fails on `path`, or on every path when it is empty.
    pub fn fail(&self, op: Op, path: &str, error: LibraryError) {
        self.add_failure(op, path, error, false);
    }

    /// The next `op` on `path` fails, or the next on any path when it is empty; later ones work.
    pub fn fail_once(&self, op: Op, path: &str, error: LibraryError) {
        self.add_failure(op, path, error, true);
    }

    fn add_failure(&self, op: Op, path: &str, error: LibraryError, once: bool) {
        let path = Some(VaultPath::new(path).unwrap()).filter(|p| !p.is_root());
        self.state().failures.push(Failure { op, path, error, once });
    }

    /// Nothing fails any more.
    pub fn heal(&self) {
        self.state().failures.clear();
    }
}

impl VaultAccess for MemoryVault {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError> {
        String::from_utf8(self.read_bytes(p)?).map_err(|_| LibraryError::Invalid(format!("{p} is not UTF-8")))
    }

    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError> {
        let mut state = self.state();
        state.begin(Op::Read, p)?;
        Ok(state.file(p)?.bytes.clone())
    }

    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError> {
        self.write_bytes(p, text.as_bytes())
    }

    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Write, p)?;
        if state.blocked(p) {
            return Err(LibraryError::NameTaken(p.clone()));
        }
        state.put(p, bytes);
        Ok(())
    }

    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Write, p)?;
        if state.file(p)?.bytes != was {
            return Err(LibraryError::Changed(p.clone()));
        }
        state.put(p, bytes);
        Ok(())
    }

    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Create, p)?;
        if state.files.contains_key(&p.fold_key()) || state.blocked(p) {
            return Err(LibraryError::NameTaken(p.clone()));
        }
        state.put(p, bytes);
        Ok(())
    }

    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Rename, from)?;
        state.rename(from, to)
    }

    /// Links are found by the file's name, with or without its folder and extension, and are written
    /// again with its name alone.
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Rename, from)?;
        state.rename(from, to)?;
        let name = |p: &VaultPath| if p.is_note() { p.stem().to_string() } else { p.name().to_string() };
        let old = [name(from), from.name().to_string(), from.parent().join(&name(from))?.to_string(), from.to_string()];
        let notes: Vec<File> = state.files.values().filter(|f| f.path.is_note()).cloned().collect();
        for note in notes {
            let Ok(text) = String::from_utf8(note.bytes) else { continue };
            let (text, count) = rewrite_links(&text, |link| old.contains(&link.target), &name(to));
            if count > 0 {
                state.put(&note.path, text.as_bytes());
            }
        }
        Ok(())
    }

    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError> {
        let mut state = self.state();
        state.begin(Op::Trash, p)?;
        state.file(p)?;
        if let Some(file) = state.files.remove(&p.fold_key()) {
            state.trash.push((file.path, file.bytes));
        }
        Ok(())
    }

    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
        let mut state = self.state();
        state.begin(Op::List, folder)?;
        let inside = format!("{}/", folder.fold_key());
        let is_in = |key: &str| folder.is_root() || key.starts_with(&inside);
        let mut paths: Vec<VaultPath> =
            state.files.iter().filter(|(key, _)| is_in(key)).map(|(_, f)| f.path.clone()).collect();
        paths.retain(|p| !p.is_hidden());
        paths.sort();
        Ok(paths)
    }

    /// A folder exists when a file is in it.
    fn exists(&self, p: &VaultPath) -> bool {
        let state = self.state();
        state.files.contains_key(&p.fold_key()) || state.is_folder(p)
    }

    fn modified_ms(&self, p: &VaultPath) -> Option<u64> {
        self.state().file(p).ok().map(|f| f.modified_ms)
    }
}
