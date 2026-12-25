//! Every operation on the reference notes of a vault: finding a source again, making its note, filling
//! and renaming it, filing its attachments.
//!
//! What chooses a citekey or a file name and then writes is a method of `Exclusive`, which only
//! `Library::exclusive` gives, to one caller at a time. Together with the check for duplicates it depends
//! on, two captures at once can never pick the same key or make the same note twice.
//!
//! An operation never waits between its writes. A failure half way is undone; when it cannot be, the error
//! says what was done.

mod attach;
mod complete;
mod content;
mod create;
mod edit;
mod file;
mod identity;
mod keep;
mod kindle;
mod links;
mod properties;
mod refresh;
mod rename;

use std::{
    ops::Deref,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

use futures::lock;
use logic::{lang::tr, path::VaultPath};

pub use attach::Naming;
pub use complete::Completion;
pub use content::KeyInputs;
pub use create::Added;
pub use file::Filed;
pub use identity::Sought;
pub use keep::{Kept, TakenBack};
pub(crate) use links::filled;
pub use links::{LinkResolver, VaultLinks, unlink};
pub use properties::Properties;
pub(crate) use properties::{cannot_carry, is_empty};
pub use rename::Named;

use crate::{
    js::{collapse_space, trim},
    metadata::lookup::LookupOptions,
    properties::PropertyKey,
    settings::Settings,
    traits::{Clock, LibraryError, VaultAccess},
};
use identity::Reservation;

/// The library of one vault. Clones are the same library; it can go to any thread.
#[derive(Clone)]
pub struct Library {
    inner: Arc<Inner>,
    /// Where this handle writes down what it does.
    kept: Option<Kept>,
}

struct Inner {
    vault: Arc<dyn VaultAccess>,
    links: Arc<dyn LinkResolver>,
    clock: Arc<dyn Clock>,
    settings: RwLock<Arc<Settings>>,
    queue: lock::Mutex<()>,
    cancelled: AtomicBool,
    /// Held from the last look at a note to the write over it, so that two operations never both see the
    /// same text and the second undo the first. Never across a wait.
    writing: Mutex<()>,
    /// Keys and identities just written, that the index may not show yet.
    reservations: Mutex<Vec<Reservation>>,
}

/// The library while no one else chooses names in it. It ends when dropped.
pub struct Exclusive<'a> {
    library: &'a Library,
    _turn: lock::MutexGuard<'a, ()>,
}

impl Deref for Exclusive<'_> {
    type Target = Library;

    fn deref(&self) -> &Library {
        self.library
    }
}

impl Library {
    pub fn new(
        vault: Arc<dyn VaultAccess>,
        links: Arc<dyn LinkResolver>,
        clock: Arc<dyn Clock>,
        settings: Settings,
    ) -> Library {
        let inner = Inner {
            vault,
            links,
            clock,
            settings: RwLock::new(Arc::new(settings)),
            queue: lock::Mutex::new(()),
            cancelled: AtomicBool::new(false),
            writing: Mutex::default(),
            reservations: Mutex::default(),
        };
        Library { inner: Arc::new(inner), kept: None }
    }

    /// Waits for every earlier exclusive operation to end. `Cancelled` once the library is stopped.
    pub async fn exclusive(&self) -> Result<Exclusive<'_>, LibraryError> {
        let turn = self.inner.queue.lock().await;
        self.assert_active()?;
        Ok(Exclusive { library: self, _turn: turn })
    }

    /// Stops the library for good: what has not started writing never will. For the end of the program, or
    /// another vault.
    pub fn cancel(&self) {
        self.inner.cancelled.store(true, Ordering::SeqCst);
    }

    /// `Cancelled` once the library is stopped. To ask after any wait, right before a write.
    pub fn assert_active(&self) -> Result<(), LibraryError> {
        if self.inner.cancelled.load(Ordering::SeqCst) { Err(LibraryError::Cancelled) } else { Ok(()) }
    }

    /// The settings as they are now; a change made later does not reach this copy.
    pub fn settings(&self) -> Arc<Settings> {
        self.inner.settings.read().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_settings(&self, settings: Settings) {
        *self.inner.settings.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(settings);
    }

    pub fn vault(&self) -> &dyn VaultAccess {
        &*self.inner.vault
    }

    pub fn clock(&self) -> &dyn Clock {
        &*self.inner.clock
    }

    pub fn links(&self) -> &dyn LinkResolver {
        &*self.inner.links
    }

    fn writing(&self) -> MutexGuard<'_, ()> {
        self.inner.writing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How the settings want lookups made.
    pub(crate) fn lookup_options(&self) -> LookupOptions {
        let mailto = trim(&self.settings().crossref_mailto).to_string();
        LookupOptions { crossref_mailto: Some(mailto).filter(|m| !m.is_empty()), ..LookupOptions::default() }
    }

    fn reservations(&self) -> MutexGuard<'_, Vec<Reservation>> {
        self.inner.reservations.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The property that holds a field in this vault.
    pub fn prop(&self, key: PropertyKey) -> String {
        self.settings().prop(key).to_string()
    }

    /// The properties of a note, as the index has them. A note that cannot be read has none: whoever edits
    /// it is told why.
    pub fn properties(&self, note: &VaultPath) -> Properties {
        self.vault().properties(note).unwrap_or_default().into()
    }

    /// The properties of a note as the disk has them now, which the index may not know yet. `Invalid` when
    /// they cannot be edited safely.
    pub fn read_properties(&self, note: &VaultPath) -> Result<Properties, LibraryError> {
        Properties::of(&self.vault().read(note)?)
    }

    /// The file is in the folder a setting names, however deep. The empty folder is the vault.
    pub fn in_folder(&self, file: &VaultPath, folder: &str) -> bool {
        folder_of(folder).is_ok_and(|folder| file.is_in(&folder))
    }

    /// The note is in the references folder. One that waits in an inbox inside that folder is not yet.
    pub fn is_reference(&self, file: &VaultPath) -> bool {
        file.is_note() && self.in_folder(file, &self.settings().references_folder) && !self.is_in_inbox(file)
    }

    /// The folder of what waits to be filed. Nothing waits when it is not set, or when it holds the library:
    /// everything filed would be filed again.
    pub fn inbox_folder(&self) -> Option<VaultPath> {
        let settings = self.settings();
        let inbox = folder_of(&settings.inbox_folder).ok().filter(|f| !f.is_root())?;
        // In other letters it is the same folder on most disks.
        let key = |folder: &VaultPath| format!("{}/", folder.fold_key());
        let holds = |folder: &str| folder_of(folder).is_ok_and(|folder| key(&folder).starts_with(&key(&inbox)));
        (!holds(&settings.references_folder) && !holds(&settings.attachments_folder)).then_some(inbox)
    }

    pub(crate) fn is_in_inbox(&self, file: &VaultPath) -> bool {
        self.inbox_folder().is_some_and(|inbox| file.is_in(&inbox))
    }

    /// Every reference note, in path order.
    pub fn reference_files(&self) -> Result<Vec<VaultPath>, LibraryError> {
        let mut files = self.vault().list(&folder_of(&self.settings().references_folder)?)?;
        let inbox = self.inbox_folder();
        files.retain(|f| f.is_note() && !inbox.as_ref().is_some_and(|inbox| f.is_in(inbox)));
        Ok(files)
    }
}

/// The folder a setting names; the vault itself when it is empty.
pub(crate) fn folder_of(setting: &str) -> Result<VaultPath, LibraryError> {
    Ok(VaultPath::new(trim(setting).trim_matches(['/', '\\']))?)
}

/// An error with what was already done when it came, for the user. A stop stays a stop.
fn after(done: &str, e: LibraryError) -> LibraryError {
    match e {
        LibraryError::Cancelled => LibraryError::Cancelled,
        e => LibraryError::Io(collapse_space(&format!(
            "{done} {}: {e}",
            tr("Then an error came", "Puis une erreur est survenue")
        ))),
    }
}
