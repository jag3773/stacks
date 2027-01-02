mod doors;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use logic::{path::VaultPath, sync::git_state::Busy};

use super::power::Power;
use crate::{doors::Clock, model::Look};

#[derive(Clone, Default)]
pub struct MemoryFolder {
    disk: Arc<Mutex<Disk>>,
    power: Power,
}

type Hook = Box<dyn FnOnce(&MemoryFolder) + Send>;

type Names = Box<dyn Fn(&VaultPath) -> bool + Send>;

#[derive(Default)]
struct Disk {
    files: BTreeMap<VaultPath, File>,
    trash: Vec<(VaultPath, Vec<u8>)>,
    replaced: Vec<(VaultPath, Vec<u8>)>,
    blind: BTreeSet<VaultPath>,
    cannot_hold: Option<Names>,
    skipped: Vec<String>,
    one_case: bool,
    gone: bool,
    full: bool,
    busy: Option<Busy>,
    clock: Option<Arc<dyn Clock>>,
    written: i64,
    inode: u64,
    mutations: usize,
    opens: usize,
    before_mutation: BTreeMap<usize, Hook>,
    before_open: BTreeMap<usize, Hook>,
}

#[derive(Clone)]
struct File {
    bytes: Arc<[u8]>,
    look: Look,
}

impl MemoryFolder {
    pub fn new() -> MemoryFolder {
        MemoryFolder::default()
    }

    pub fn with_power(self, power: &Power) -> MemoryFolder {
        MemoryFolder { power: power.clone(), ..self }
    }

    pub fn with_clock(self, clock: Arc<dyn Clock>) -> MemoryFolder {
        self.disk().clock = Some(clock);
        self
    }

    pub fn with_one_case(self) -> MemoryFolder {
        self.disk().one_case = true;
        self
    }

    pub fn has_one_case(&self) -> bool {
        self.disk().one_case
    }

    pub fn power(&self) -> &Power {
        &self.power
    }

    pub fn write(&self, p: &str, text: impl AsRef<[u8]>) -> VaultPath {
        let mut disk = self.disk();
        let mtime_ns = disk.now_ns();
        disk.put(&path(p), text.as_ref(), mtime_ns)
    }

    pub fn write_at(&self, p: &str, text: impl AsRef<[u8]>, mtime_ms: i64) -> VaultPath {
        self.disk().put(&path(p), text.as_ref(), mtime_ms.saturating_mul(1_000_000))
    }

    pub fn remove(&self, p: &str) -> bool {
        self.disk().files.remove(&path(p)).is_some()
    }

    pub fn move_file(&self, from: &str, to: &str) {
        let mut disk = self.disk();
        let file = disk.files.remove(&path(from)).expect("the file to move is there");
        disk.files.insert(path(to), file);
    }

    pub fn read(&self, p: &str) -> Option<Vec<u8>> {
        self.disk().files.get(&path(p)).map(|file| file.bytes.to_vec())
    }

    pub fn text(&self, p: &str) -> Option<String> {
        self.read(p).map(|bytes| String::from_utf8(bytes).expect("the file is a text"))
    }

    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        self.disk().files.iter().map(|(p, file)| (p.to_string(), file.bytes.to_vec())).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.disk().files.keys().map(VaultPath::to_string).collect()
    }

    pub fn trashed(&self) -> Vec<(VaultPath, Vec<u8>)> {
        self.disk().trash.clone()
    }

    pub fn replaced(&self) -> Vec<(VaultPath, Vec<u8>)> {
        self.disk().replaced.clone()
    }

    pub fn before_mutation(&self, n: usize, hook: impl FnOnce(&MemoryFolder) + Send + 'static) {
        self.disk().before_mutation.insert(n, Box::new(hook));
    }

    pub fn before_open(&self, n: usize, hook: impl FnOnce(&MemoryFolder) + Send + 'static) {
        self.disk().before_open.insert(n, Box::new(hook));
    }

    pub fn mutations(&self) -> usize {
        self.disk().mutations
    }

    pub fn opens(&self) -> usize {
        self.disk().opens
    }

    pub fn blind(&self, folder: &str, blind: bool) {
        let mut disk = self.disk();
        if blind {
            disk.blind.insert(path(folder))
        } else {
            disk.blind.remove(&path(folder))
        };
    }

    pub fn cannot_hold(&self, names: impl Fn(&VaultPath) -> bool + Send + 'static) {
        self.disk().cannot_hold = Some(Box::new(names));
    }

    pub fn skip(&self, what: &str) {
        self.disk().skipped.push(what.to_string());
    }

    pub fn gone(&self, gone: bool) {
        self.disk().gone = gone;
    }

    pub fn full(&self, full: bool) {
        self.disk().full = full;
    }

    pub fn set_busy(&self, busy: Option<Busy>) {
        self.disk().busy = busy;
    }

    fn disk(&self) -> MutexGuard<'_, Disk> {
        self.disk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Disk {
    fn now_ns(&mut self) -> i64 {
        match &self.clock {
            Some(clock) => clock.now_ms().saturating_mul(1_000_000),
            None => {
                self.written += 1;
                (1_000_000_000 + self.written) * 1_000_000_000
            }
        }
    }

    fn new_inode(&mut self) -> u64 {
        self.inode += 1;
        self.inode
    }

    fn put(&mut self, p: &VaultPath, bytes: &[u8], mtime_ns: i64) -> VaultPath {
        let p = self.spelled(p);
        let known = self.files.get(&p).map(|file| file.look.inode);
        let inode = known.unwrap_or_else(|| self.new_inode());
        let look = Look { size: bytes.len() as u64, mtime_ns, inode, changed_ns: self.now_ns() };
        self.files.insert(p.clone(), File { bytes: bytes.into(), look });
        p
    }

    fn key(&self, p: &VaultPath) -> String {
        if self.one_case { p.fold_key() } else { p.to_string() }
    }

    fn spelled(&self, p: &VaultPath) -> VaultPath {
        let parts: Vec<&str> = p.as_str().split('/').collect();
        for n in (1..=parts.len()).rev() {
            let key = self.key(&path(&parts[..n].join("/")));
            let held = self.files.keys().find_map(|file| first_parts(file, n).filter(|held| self.key(held) == key));
            if let Some(held) = held {
                return held.join(&parts[n..].join("/")).expect("the parts of a path make a path");
            }
        }
        p.clone()
    }

    fn taken(&self, p: &VaultPath, itself: Option<&VaultPath>) -> bool {
        let depth = p.as_str().split('/').count();
        self.files.keys().filter(|file| Some(*file) != itself).any(|file| {
            let in_file = file.as_str().split('/').count();
            (1..=depth.min(in_file)).any(|n| {
                let (ours, theirs) = (first_parts(p, n), first_parts(file, n));
                let whole = n == depth || n == in_file;
                ours.as_ref().map(|o| self.key(o)) == theirs.as_ref().map(|t| self.key(t)) && (whole || ours != theirs)
            })
        })
    }
}

fn path(s: &str) -> VaultPath {
    VaultPath::new(s).expect("a test names a path of the vault")
}

fn first_parts(p: &VaultPath, n: usize) -> Option<VaultPath> {
    let parts: Vec<&str> = p.as_str().split('/').collect();
    Some(path(&parts.get(..n)?.join("/")))
}

#[cfg(test)]
mod tests;
