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

#[derive(Clone)]
pub struct Library {
    inner: Arc<Inner>,
    kept: Option<Kept>,
}

struct Inner {
    vault: Arc<dyn VaultAccess>,
    links: Arc<dyn LinkResolver>,
    clock: Arc<dyn Clock>,
    settings: RwLock<Arc<Settings>>,
    queue: lock::Mutex<()>,
    cancelled: AtomicBool,
    writing: Mutex<()>,
    reservations: Mutex<Vec<Reservation>>,
}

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

    pub async fn exclusive(&self) -> Result<Exclusive<'_>, LibraryError> {
        let turn = self.inner.queue.lock().await;
        self.assert_active()?;
        Ok(Exclusive { library: self, _turn: turn })
    }

    pub fn cancel(&self) {
        self.inner.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn assert_active(&self) -> Result<(), LibraryError> {
        if self.inner.cancelled.load(Ordering::SeqCst) { Err(LibraryError::Cancelled) } else { Ok(()) }
    }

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

    pub(crate) fn lookup_options(&self) -> LookupOptions {
        let mailto = trim(&self.settings().crossref_mailto).to_string();
        LookupOptions { crossref_mailto: Some(mailto).filter(|m| !m.is_empty()), ..LookupOptions::default() }
    }

    fn reservations(&self) -> MutexGuard<'_, Vec<Reservation>> {
        self.inner.reservations.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn prop(&self, key: PropertyKey) -> String {
        self.settings().prop(key).to_string()
    }

    pub fn properties(&self, note: &VaultPath) -> Properties {
        self.vault().properties(note).unwrap_or_default().into()
    }

    pub fn read_properties(&self, note: &VaultPath) -> Result<Properties, LibraryError> {
        Properties::of(&self.vault().read(note)?)
    }

    pub fn in_folder(&self, file: &VaultPath, folder: &str) -> bool {
        folder_of(folder).is_ok_and(|folder| file.is_in(&folder))
    }

    pub fn is_reference(&self, file: &VaultPath) -> bool {
        file.is_note() && self.in_folder(file, &self.settings().references_folder) && !self.is_in_inbox(file)
    }

    pub fn inbox_folder(&self) -> Option<VaultPath> {
        let settings = self.settings();
        let inbox = folder_of(&settings.inbox_folder).ok().filter(|f| !f.is_root())?;
        let key = |folder: &VaultPath| format!("{}/", folder.fold_key());
        let holds = |folder: &str| folder_of(folder).is_ok_and(|folder| key(&folder).starts_with(&key(&inbox)));
        (!holds(&settings.references_folder) && !holds(&settings.attachments_folder)).then_some(inbox)
    }

    pub(crate) fn is_in_inbox(&self, file: &VaultPath) -> bool {
        self.inbox_folder().is_some_and(|inbox| file.is_in(&inbox))
    }

    pub fn reference_files(&self) -> Result<Vec<VaultPath>, LibraryError> {
        let mut files = self.vault().list(&folder_of(&self.settings().references_folder)?)?;
        let inbox = self.inbox_folder();
        files.retain(|f| f.is_note() && !inbox.as_ref().is_some_and(|inbox| f.is_in(inbox)));
        Ok(files)
    }
}

pub(crate) fn folder_of(setting: &str) -> Result<VaultPath, LibraryError> {
    Ok(VaultPath::new(trim(setting).trim_matches(['/', '\\']))?)
}

fn after(done: &str, e: LibraryError) -> LibraryError {
    match e {
        LibraryError::Cancelled => LibraryError::Cancelled,
        e => LibraryError::Io(collapse_space(&format!(
            "{done} {}: {e}",
            tr("Then an error came", "Puis une erreur est survenue")
        ))),
    }
}
