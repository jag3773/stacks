use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, Library};
use crate::{roundtrip::sha256, traits::LibraryError};

const LIMIT: usize = 64 << 20;
const FILES_LIMIT: usize = 256 << 20;

enum Step {
    Rewrote { note: VaultPath, before: String, after: String },
    Moved { from: VaultPath, to: VaultPath, text: String },
    Trashed { note: VaultPath, text: String },
    Replaced { file: VaultPath, before: Vec<u8>, after: String },
}

#[derive(Default)]
struct Record {
    files: usize,
    steps: Vec<Step>,
    bytes: usize,
    over: bool,
}

#[derive(Clone, Default)]
pub struct Kept(Arc<Mutex<Record>>);

impl PartialEq for Kept {
    fn eq(&self, other: &Kept) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kept({} steps)", self.record().steps.len())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TakenBack {
    pub restored: Vec<VaultPath>,
    pub left: Vec<(VaultPath, String)>,
}

impl Kept {
    fn record(&self) -> MutexGuard<'_, Record> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn add(&self, step: Step) {
        let mut record = self.record();
        record.bytes += match &step {
            Step::Rewrote { before, after, .. } => before.len() + after.len(),
            Step::Moved { text, .. } | Step::Trashed { text, .. } => text.len(),
            Step::Replaced { .. } => 0,
        };
        if record.over || record.bytes > LIMIT {
            (record.over, record.steps) = (true, Vec::new());
        } else {
            record.steps.push(step);
        }
    }

    pub(super) fn may_rewrite(&self, note: &VaultPath, before: &str, after: &str) -> Result<(), LibraryError> {
        let record = self.record();
        let holds_a_file = record.steps.iter().any(|step| matches!(step, Step::Replaced { .. }));
        if holds_a_file && record.bytes + before.len() + after.len() > LIMIT {
            return Err(too_large(note));
        }
        Ok(())
    }

    pub(super) fn rewrote(&self, note: &VaultPath, before: &str, after: &str) {
        self.add(Step::Rewrote { note: note.clone(), before: before.into(), after: after.into() });
    }

    pub(super) fn trashed(&self, note: &VaultPath, text: &str) {
        self.add(Step::Trashed { note: note.clone(), text: text.into() });
    }

    pub(super) fn moved(&self, from: &VaultPath, to: &VaultPath, text: String) {
        self.add(Step::Moved { from: from.clone(), to: to.clone(), text });
    }

    pub fn files(&self) -> Vec<(VaultPath, String)> {
        let file = |step: &Step| match step {
            Step::Replaced { file, before, .. } => Some((file.clone(), sha256(before))),
            _ => None,
        };
        self.record().steps.iter().filter_map(file).collect()
    }

    pub fn is_whole(&self) -> bool {
        !self.record().steps.is_empty()
    }

    pub fn take_back(&self, library: &Exclusive) -> TakenBack {
        let steps = std::mem::take(&mut self.record().steps);
        let mut out = TakenBack::default();
        let mut restored = BTreeSet::new();
        let mut stuck = BTreeSet::new();
        for step in steps.into_iter().rev() {
            let (was, now) = match &step {
                Step::Rewrote { note, .. } | Step::Trashed { note, .. } => (note, note),
                Step::Moved { from, to, .. } => (from, to),
                Step::Replaced { file, .. } => (file, file),
            };
            if stuck.contains(now) {
                stuck.insert(was.clone());
                continue;
            }
            match undo(library, &step) {
                Ok(()) => {
                    restored.remove(now);
                    restored.insert(was.clone());
                }
                Err(why) => {
                    restored.remove(now);
                    stuck.extend([was.clone(), now.clone()]);
                    out.left.push((now.clone(), why.to_string()));
                }
            }
        }
        out.restored = restored.into_iter().collect();
        out
    }
}

fn too_large(file: &VaultPath) -> LibraryError {
    let why = tr(
        "too large to be taken back, so it is left as it is",
        "trop gros pour pouvoir être rétabli, il est laissé tel quel",
    );
    LibraryError::Invalid(logic::lang::colon(file.name(), why))
}

fn changed() -> LibraryError {
    LibraryError::Invalid(tr("it changed since", "elle a changé depuis").into())
}

fn undo(library: &Exclusive, step: &Step) -> Result<(), LibraryError> {
    library.assert_active()?;
    let vault = library.vault();
    match step {
        Step::Rewrote { note, before, after } => {
            if library.replace(note, after, before)? {
                return Ok(());
            }
            Err(changed())
        }
        Step::Replaced { file, before, after } => {
            let now = vault.read_bytes(file)?;
            if sha256(&now) != *after {
                return Err(changed());
            }
            vault.replace(file, &now, before)
        }
        Step::Trashed { note, text } => vault.create(note, text.as_bytes()),
        Step::Moved { from, to, text } => {
            if vault.read(to)? != *text {
                return Err(changed());
            }
            vault.rename_and_relink(to, from)?;
            library.follow(to, from);
            Ok(())
        }
    }
}

impl Exclusive<'_> {
    pub fn replace_file(
        &self,
        file: &VaultPath,
        was: &[u8],
        bytes: &[u8],
        kept: Option<&Kept>,
    ) -> Result<(), LibraryError> {
        if let Some(kept) = kept {
            let mut record = kept.record();
            if record.over || record.files + was.len() > FILES_LIMIT {
                return Err(too_large(file));
            }
            record.files += was.len();
        }
        self.vault().replace(file, was, bytes)?;
        if let Some(kept) = kept {
            kept.add(Step::Replaced { file: file.clone(), before: was.to_vec(), after: sha256(bytes) });
        }
        Ok(())
    }
}

impl Library {
    pub fn keeping(&self) -> (Library, Kept) {
        let kept = Kept::default();
        (Library { inner: self.inner.clone(), kept: Some(kept.clone()) }, kept)
    }
}
