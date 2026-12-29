//! A vault that lets another program act in the middle of an operation, and whose index may lag behind the
//! disk, as the app's does just after a write.

use std::{collections::HashMap, sync::Mutex};

use library::traits::{LibraryError, VaultAccess};
use logic::{front::PropertyValue, path::VaultPath};

use crate::common::{MemoryVault, Op};

type Hook = Box<dyn Fn(&MemoryVault, &VaultPath) + Send + Sync>;
type Step = Box<dyn Fn(&MemoryVault, Op, &VaultPath) -> Result<(), LibraryError> + Send + Sync>;
type Indexed = HashMap<VaultPath, Vec<(String, PropertyValue)>>;

#[derive(Default)]
pub struct Hooked {
    pub disk: MemoryVault,
    before: Mutex<Option<Step>>,
    after_read: Mutex<Option<Hook>>,
    index: Mutex<Option<Indexed>>,
}

impl Hooked {
    pub fn new(disk: MemoryVault) -> Hooked {
        Hooked { disk, ..Hooked::default() }
    }

    /// Runs before each operation, which fails with the error it gives.
    #[allow(dead_code)] // each test binary uses its own part
    pub fn before(
        &self,
        step: impl Fn(&MemoryVault, Op, &VaultPath) -> Result<(), LibraryError> + Send + Sync + 'static,
    ) {
        *self.before.lock().unwrap() = Some(Box::new(step));
    }

    fn step(&self, op: Op, p: &VaultPath) -> Result<(), LibraryError> {
        self.before.lock().unwrap().as_ref().map_or(Ok(()), |step| step(&self.disk, op, p))
    }

    /// Runs just after each read of a file, before the library acts on what it read.
    pub fn after_read(&self, hook: impl Fn(&MemoryVault, &VaultPath) + Send + Sync + 'static) {
        *self.after_read.lock().unwrap() = Some(Box::new(hook));
    }

    /// From now on the index answers what it knows today; a newer note is unknown to it.
    pub fn freeze_index(&self) {
        let notes = self.disk.list(&VaultPath::root()).unwrap();
        let known =
            notes.into_iter().filter(VaultPath::is_note).map(|p| (p.clone(), self.disk.properties(&p).unwrap()));
        *self.index.lock().unwrap() = Some(known.collect());
    }

    /// The index catches up with the disk.
    pub fn thaw_index(&self) {
        *self.index.lock().unwrap() = None;
    }
}

impl VaultAccess for Hooked {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError> {
        self.step(Op::Read, p)?;
        let text = self.disk.read(p);
        if let Some(hook) = &*self.after_read.lock().unwrap() {
            hook(&self.disk, p);
        }
        text
    }
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError> {
        self.step(Op::Read, p)?;
        self.disk.read_bytes(p)
    }
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError> {
        self.step(Op::Write, p)?;
        self.disk.write(p, text)
    }
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.step(Op::Write, p)?;
        self.disk.write_bytes(p, bytes)
    }
    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError> {
        self.step(Op::Write, p)?;
        self.disk.replace(p, was, bytes)
    }
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError> {
        self.step(Op::Create, p)?;
        self.disk.create(p, bytes)
    }
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        self.step(Op::Rename, from)?;
        self.disk.rename(from, to)
    }
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError> {
        self.step(Op::Rename, from)?;
        self.disk.rename_and_relink(from, to)
    }
    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError> {
        self.step(Op::Trash, p)?;
        self.disk.trash(p)
    }
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError> {
        self.step(Op::List, folder)?;
        self.disk.list(folder)
    }
    fn exists(&self, p: &VaultPath) -> bool {
        self.disk.exists(p)
    }
    fn modified_ms(&self, p: &VaultPath) -> Option<u64> {
        self.disk.modified_ms(p)
    }
    fn properties(&self, p: &VaultPath) -> Result<Vec<(String, PropertyValue)>, LibraryError> {
        match &*self.index.lock().unwrap() {
            Some(index) => index.get(p).cloned().ok_or_else(|| LibraryError::NotFound(p.clone())),
            None => self.disk.properties(p),
        }
    }
}
