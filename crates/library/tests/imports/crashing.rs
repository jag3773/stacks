//! A vault that stops working at a chosen operation, for good as after a kill, or once as a disk that
//! refuses; and one where another program acts in the middle of an operation.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use library::traits::{LibraryError, VaultAccess};
use logic::path::VaultPath;

use crate::common::MemoryVault;

type Hook = Box<dyn Fn(&MemoryVault, &str, &VaultPath) + Send + Sync>;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    /// Nothing works any more: the program is dead.
    Kill,
    /// The same, and a rename under way moved its file without rewriting the links.
    KillInRename,
    /// One operation fails, the next ones work.
    Once,
}

#[derive(Default)]
pub struct Crashing {
    pub disk: MemoryVault,
    /// Operations left before the failure.
    fuse: Mutex<Option<(usize, Failure)>>,
    count: Mutex<usize>,
    before: Mutex<Option<Hook>>,
    /// Renames look for no link, which the vault in memory does by reading every note.
    pub plain_renames: AtomicBool,
}

impl Crashing {
    pub fn new(disk: MemoryVault) -> Crashing {
        Crashing { disk, ..Crashing::default() }
    }

    /// The operation number `at`, from 0, fails.
    pub fn fail_at(&self, at: usize, failure: Failure) {
        *self.fuse.lock().unwrap() = Some((at, failure));
    }

    /// Works again, and counts from 0.
    pub fn heal(&self) {
        *self.fuse.lock().unwrap() = None;
        *self.count.lock().unwrap() = 0;
    }

    /// How many operations were asked since `heal`.
    pub fn count(&self) -> usize {
        *self.count.lock().unwrap()
    }

    /// Runs before each operation, with its name: "read", "write", "create", "rename", "trash" or "list".
    #[allow(dead_code)] // the round trip does not need it
    pub fn before(&self, hook: impl Fn(&MemoryVault, &str, &VaultPath) + Send + Sync + 'static) {
        *self.before.lock().unwrap() = Some(Box::new(hook));
    }

    fn step(&self, op: &str, p: &VaultPath) -> Result<(), (Failure, LibraryError)> {
        if let Some(hook) = &*self.before.lock().unwrap() {
            hook(&self.disk, op, p);
        }
        *self.count.lock().unwrap() += 1;
        let mut fuse = self.fuse.lock().unwrap();
        let Some((left, failure)) = *fuse else { return Ok(()) };
        if left > 0 {
            *fuse = Some((left - 1, failure));
            return Ok(());
        }
        // Only the first operation of a kill can be half done.
        *fuse = if failure == Failure::Once { None } else { Some((0, Failure::Kill)) };
        Err((failure, LibraryError::Io("the disk refuses".into())))
    }

    fn ask(&self, op: &str, p: &VaultPath) -> Result<(), LibraryError> {
        self.step(op, p).map_err(|(_, e)| e)
    }
}

impl VaultAccess for Crashing {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError> {
        self.ask("read", p)?;
        self.disk.read(p)
    }
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError> {
        self.ask("read", p)?;
        self.disk.read_bytes(p)
    }
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError> {
        self.write_bytes(p, text.as_bytes())
    }
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.ask("write", p)?;
        self.disk.write_bytes(p, bytes)
    }
    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError> {
        self.ask("write", p)?;
        self.disk.replace(p, was, bytes)
    }
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.ask("create", p)?;
        self.disk.create(p, bytes)
    }
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        self.ask("rename", from)?;
        self.disk.rename(from, to)
    }
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        if let Err((failure, e)) = self.step("rename", from) {
            if failure == Failure::KillInRename {
                self.disk.rename(from, to)?;
            }
            return Err(e);
        }
        if self.plain_renames.load(Ordering::SeqCst) {
            return self.disk.rename(from, to);
        }
        self.disk.rename_and_relink(from, to)
    }
    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError> {
        self.ask("trash", p)?;
        self.disk.trash(p)
    }
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
        self.ask("list", folder)?;
        self.disk.list(folder)
    }
    fn exists(&self, p: &VaultPath) -> bool {
        self.disk.exists(p)
    }
    fn modified_ms(&self, p: &VaultPath) -> Option<u64> {
        self.disk.modified_ms(p)
    }
}
