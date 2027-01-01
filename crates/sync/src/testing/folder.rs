//! A vault's folder in memory, and the worst a real one can do: another program that writes at the wrong moment, a disk
//! that takes two letters for one or refuses a name, a folder that cannot be read, a kill.
//!
//! Nothing that leaves it is forgotten: `trashed` and `replaced` have every content an engine took away, so that a test
//! can prove that nothing was lost. What the engine sees of it is in `doors`.

mod doors;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use logic::{path::VaultPath, sync::git_state::Busy};

use super::power::Power;
use crate::{doors::Clock, model::Look};

/// A folder. Clones are the same one: one goes to the engine, one stays with the test.
#[derive(Clone, Default)]
pub struct MemoryFolder {
    disk: Arc<Mutex<Disk>>,
    power: Power,
}

/// Something a test does at a chosen moment, as another program would.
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
    /// Two names that differ in case or accent encoding are one.
    one_case: bool,
    gone: bool,
    full: bool,
    busy: Option<Busy>,
    clock: Option<Arc<dyn Clock>>,
    /// Without a clock, each write is a second after the last one, from 2001 on.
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

/// What another program, the user or the system does to the folder. None of it is refused, or counted.
impl MemoryFolder {
    pub fn new() -> MemoryFolder {
        MemoryFolder::default()
    }

    /// Goes off with the rest of a device.
    pub fn with_power(self, power: &Power) -> MemoryFolder {
        MemoryFolder { power: power.clone(), ..self }
    }

    /// What `write` writes is dated by this clock.
    pub fn with_clock(self, clock: Arc<dyn Clock>) -> MemoryFolder {
        self.disk().clock = Some(clock);
        self
    }

    /// A disk that takes `Note.md` and `note.md` for one file, as those of a Mac and of Windows do.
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

    /// Writes a file in place, as an editor does: it is the same file (`inode`), with another date. On a disk of one
    /// case it goes to the file, or the folder, that has the name in other letters. Returns its path.
    pub fn write(&self, p: &str, text: impl AsRef<[u8]>) -> VaultPath {
        let mut disk = self.disk();
        let mtime_ns = disk.now_ns();
        disk.put(&path(p), text.as_ref(), mtime_ns)
    }

    /// The same, dated as told, in milliseconds since 1970: a file put back from an archive, for instance.
    pub fn write_at(&self, p: &str, text: impl AsRef<[u8]>, mtime_ms: i64) -> VaultPath {
        self.disk().put(&path(p), text.as_ref(), mtime_ms.saturating_mul(1_000_000))
    }

    /// Deletes a file for good; false if it was not there.
    pub fn remove(&self, p: &str) -> bool {
        self.disk().files.remove(&path(p)).is_some()
    }

    /// Moves a file, over another one if there is: the file itself does not change.
    pub fn move_file(&self, from: &str, to: &str) {
        let mut disk = self.disk();
        let file = disk.files.remove(&path(from)).expect("the file to move is there");
        disk.files.insert(path(to), file);
    }

    /// The content of a file, if it is there under these very letters.
    pub fn read(&self, p: &str) -> Option<Vec<u8>> {
        self.disk().files.get(&path(p)).map(|file| file.bytes.to_vec())
    }

    pub fn text(&self, p: &str) -> Option<String> {
        self.read(p).map(|bytes| String::from_utf8(bytes).expect("the file is a text"))
    }

    /// Every file and its content: two folders in sync have equal ones.
    pub fn files(&self) -> BTreeMap<String, Vec<u8>> {
        self.disk().files.iter().map(|(p, file)| (p.to_string(), file.bytes.to_vec())).collect()
    }

    pub fn names(&self) -> Vec<String> {
        self.disk().files.keys().map(VaultPath::to_string).collect()
    }

    /// Every file the engine put in the trash, in order.
    pub fn trashed(&self) -> Vec<(VaultPath, Vec<u8>)> {
        self.disk().trash.clone()
    }

    /// Every content the engine wrote another one over, in order.
    pub fn replaced(&self) -> Vec<(VaultPath, Vec<u8>)> {
        self.disk().replaced.clone()
    }

    /// Runs `hook` just before the engine's n-th change is looked at (`place`, `rename` and `trash`, from 1, refused
    /// ones too): the engine has decided, and what it decided on is not true any more.
    pub fn before_mutation(&self, n: usize, hook: impl FnOnce(&MemoryFolder) + Send + 'static) {
        self.disk().before_mutation.insert(n, Box::new(hook));
    }

    /// Runs `hook` just before the engine opens a file for the n-th time, from 1: it changed since it was seen.
    pub fn before_open(&self, n: usize, hook: impl FnOnce(&MemoryFolder) + Send + 'static) {
        self.disk().before_open.insert(n, Box::new(hook));
    }

    /// The changes asked by the engine since the beginning, refused ones too. `Power::changes` has those done.
    pub fn mutations(&self) -> usize {
        self.disk().mutations
    }

    pub fn opens(&self) -> usize {
        self.disk().opens
    }

    /// A folder that cannot be read, nor anything in it; or that can again.
    pub fn blind(&self, folder: &str, blind: bool) {
        let mut disk = self.disk();
        if blind {
            disk.blind.insert(path(folder))
        } else {
            disk.blind.remove(&path(folder))
        };
    }

    /// Names this disk has no way to write.
    pub fn cannot_hold(&self, names: impl Fn(&VaultPath) -> bool + Send + 'static) {
        self.disk().cannot_hold = Some(Box::new(names));
    }

    /// Something that cannot be synced, told by each scan.
    pub fn skip(&self, what: &str) {
        self.disk().skipped.push(what.to_string());
    }

    /// The whole folder is not there: its disk was unplugged; or it is back, as it was.
    pub fn gone(&self, gone: bool) {
        self.disk().gone = gone;
    }

    /// No room left on the disk: a file being filled fails.
    pub fn full(&self, full: bool) {
        self.disk().full = full;
    }

    /// Git is at work in the folder.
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

    /// A file that was not there before, even if one had its name.
    fn new_inode(&mut self) -> u64 {
        self.inode += 1;
        self.inode
    }

    fn put(&mut self, p: &VaultPath, bytes: &[u8], mtime_ns: i64) -> VaultPath {
        let p = self.spelled(p);
        let known = self.files.get(&p).map(|file| file.look.inode);
        let inode = known.unwrap_or_else(|| self.new_inode());
        let look = Look { size: bytes.len() as u64, mtime_ns, inode };
        self.files.insert(p.clone(), File { bytes: bytes.into(), look });
        p
    }

    /// What this disk compares two names by.
    fn key(&self, p: &VaultPath) -> String {
        if self.one_case { p.fold_key() } else { p.to_string() }
    }

    /// `p` in the letters the disk already has for it, or for the folders it is in.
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

    /// Another file than `itself` stands where `p` would go: it has the name, in these letters or others, or it is a
    /// folder's name on one side and a file's on the other. A folder that exists in other letters is taken too: the
    /// file would land in it, under another path than the one asked.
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

/// The folder or file named by the first `n` parts of `p`.
fn first_parts(p: &VaultPath, n: usize) -> Option<VaultPath> {
    let parts: Vec<&str> = p.as_str().split('/').collect();
    Some(path(&parts.get(..n)?.join("/")))
}

#[cfg(test)]
mod tests;
