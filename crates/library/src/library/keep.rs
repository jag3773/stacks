//! What a series of edits did to the vault, kept so that it can be taken back.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use logic::{lang::tr, path::VaultPath};

use super::{Exclusive, Library};
use crate::{roundtrip::sha256, traits::LibraryError};

/// What is kept for one series, in bytes. Past that nothing is kept, and there is no way back.
// ponytail: in memory, so it goes with the program. A backup in the vault, as an import has, if that is missed.
const LIMIT: usize = 64 << 20;
/// Files that are no notes, PDFs, kept for one series. One that goes past it is not written over.
const FILES_LIMIT: usize = 256 << 20;

enum Step {
    Rewrote {
        note: VaultPath,
        before: String,
        after: String,
    },
    /// `text` is what the note held just after.
    Moved {
        from: VaultPath,
        to: VaultPath,
        text: String,
    },
    Trashed {
        note: VaultPath,
        text: String,
    },
    /// A file that is no note. What it became is known by its hash.
    Replaced {
        file: VaultPath,
        before: Vec<u8>,
        after: String,
    },
}

#[derive(Default)]
struct Record {
    /// Bytes of the files that are no notes.
    files: usize,
    steps: Vec<Step>,
    bytes: usize,
    over: bool,
}

/// The edits made through the handle `Library::keeping` gave with it.
#[derive(Clone, Default)]
pub struct Kept(Arc<Mutex<Record>>);

/// The same record.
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

/// What taking edits back came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TakenBack {
    /// The notes and files that are as they were.
    pub restored: Vec<VaultPath>,
    /// Those left as they are, and why.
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
            // `replace_file` counted it.
            Step::Replaced { .. } => 0,
        };
        if record.over || record.bytes > LIMIT {
            (record.over, record.steps) = (true, Vec::new());
        } else {
            record.steps.push(step);
        }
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

    /// The files that are no notes, and the hash each has once it is taken back.
    pub fn files(&self) -> Vec<(VaultPath, String)> {
        let file = |step: &Step| match step {
            Step::Replaced { file, before, .. } => Some((file.clone(), sha256(before))),
            _ => None,
        };
        self.record().steps.iter().filter_map(file).collect()
    }

    /// There is something to take back, and all of it was kept.
    pub fn is_whole(&self) -> bool {
        !self.record().steps.is_empty()
    }

    /// Undoes the edits, the last first. A note that is no longer as they left it stays as it is, with its name;
    /// so does one whose place is taken. What went to the trash is written again, and its copy stays there.
    pub fn take_back(&self, library: &Exclusive) -> TakenBack {
        let steps = std::mem::take(&mut self.record().steps);
        let mut out = TakenBack::default();
        let mut restored = BTreeSet::new();
        // What a note that stays was called before, for its earlier edits.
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
    /// Writes a file that is no note, a PDF, over the content that was read. The way back is kept in `kept`: a file
    /// too large for that is refused.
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
                let why = tr(
                    "too large to be taken back, so it is left as it is",
                    "trop gros pour pouvoir être rétabli, il est laissé tel quel",
                );
                return Err(LibraryError::Invalid(logic::lang::colon(file.name(), why)));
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
    /// The same library, by a handle that keeps what is edited, renamed or put in the trash through it. Files it
    /// makes are not kept, nor are those an import changes: it has a backup of its own.
    pub fn keeping(&self) -> (Library, Kept) {
        let kept = Kept::default();
        (Library { inner: self.inner.clone(), kept: Some(kept.clone()) }, kept)
    }
}
