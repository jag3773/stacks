use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, PoisonError},
};

use futures::{FutureExt, future::BoxFuture, lock::Mutex};
use library::{
    automatic::Mode,
    batch_actions::{BatchActions, CompleteKindle},
    completion::Completer,
    extract::{ExtractSummary, describe_extraction, extract, extract_from},
    fulltext::FullText,
    identifiers::Identifier,
    importers::plan::ImportPlan,
    inbox::Inbox,
    library::Library,
    metadata::lookup::{LookupOptions, LookupResult, lookup, lookup_book_by_title},
    roundtrip::{Extraction, RoundTrip, RoundTripUi},
    settings::{self, ImportChoices, PLUGIN_FOLDER, SETTINGS_PATH},
    traits::{Http, LibraryError},
    zotero_import::{self, Imported, Run, Undone},
};
use logic::{lang::tr, path::VaultPath};
use store::Vault;

use crate::{Computer, IndexLinks, IndexedVault, LocalClock, Pdfium, VaultIndex, Web, refused, vault::Moves};

pub struct Shelf {
    pub library: Library,
    pub inbox: Inbox,
    pub completer: Completer,
    pub full_text: FullText,
    index: Arc<VaultIndex>,
    http: Arc<dyn Http>,
    pub(crate) computer: Computer,
    annotations: Annotations,
    trips: Mutex<()>,
    moves: Moves,
    pub(crate) made: std::sync::Mutex<BTreeMap<VaultPath, String>>,
}

pub fn plugin_installed(vault: &Vault) -> bool {
    VaultPath::new(PLUGIN_FOLDER).is_ok_and(|folder| vault.exists(&folder))
}

impl Shelf {
    pub fn open(root: &Path) -> Result<Shelf, LibraryError> {
        let index = VaultIndex::open(root).map_err(refused)?;
        index.catch_up().map_err(refused)?;
        Shelf::over(Arc::new(index))
    }

    pub fn over(index: Arc<VaultIndex>) -> Result<Shelf, LibraryError> {
        Shelf::with_network(index, Arc::new(Web::new()))
    }

    pub fn with_network(index: Arc<VaultIndex>, http: Arc<dyn Http>) -> Result<Shelf, LibraryError> {
        let vault = Arc::new(IndexedVault::new(index.clone()));
        let (moves, settings) = (vault.moves(), settings::load(&*vault)?);
        let library = Library::new(vault, Arc::new(IndexLinks::new(index.clone())), Arc::new(LocalClock), settings);
        Ok(Shelf {
            inbox: Inbox::new(library.clone(), http.clone(), Arc::new(Pdfium)),
            completer: Completer::new(library.clone(), http.clone()),
            full_text: FullText::new(library.clone(), http.clone()),
            computer: Computer::new(index.vault().root()),
            annotations: Annotations(library.clone()),
            trips: Mutex::default(),
            made: std::sync::Mutex::default(),
            moves,
            library,
            index,
            http,
        })
    }

    pub fn index(&self) -> &Arc<VaultIndex> {
        &self.index
    }

    pub fn http(&self) -> &dyn Http {
        &*self.http
    }

    pub(crate) fn shared_http(&self) -> Arc<dyn Http> {
        self.http.clone()
    }

    pub fn moves(&self) -> Vec<(VaultPath, VaultPath)> {
        self.moves.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn has_moves(&self) -> bool {
        !self.moves.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    pub fn take_moves(&self) -> Vec<(VaultPath, VaultPath)> {
        std::mem::take(&mut *self.moves.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub async fn look_up(&self, id: &Identifier) -> LookupResult {
        lookup(id, &*self.http, self.library.clock(), &self.lookup_options()).await
    }

    pub async fn look_up_book(&self, title: &str, author: &str) -> LookupResult {
        let authors = [author.to_string()];
        lookup_book_by_title(title, &authors, &*self.http, self.library.clock(), &self.lookup_options()).await
    }

    fn lookup_options(&self) -> LookupOptions {
        let mailto = self.library.settings().crossref_mailto.trim().to_string();
        LookupOptions { crossref_mailto: Some(mailto).filter(|m| !m.is_empty()), ..Default::default() }
    }

    pub async fn settings_changed(&self) -> Result<bool, LibraryError> {
        let turn = self.library.exclusive().await?;
        let path = VaultPath::new(SETTINGS_PATH)?;
        let text = match turn.vault().read(&path) {
            Err(LibraryError::NotFound(_)) => return Ok(false),
            read => read?,
        };
        let before = turn.settings();
        let Some(now) = before.reloaded(&text) else {
            let why = tr("the settings cannot be read", "les réglages ne peuvent pas être lus");
            return Err(LibraryError::Invalid(format!("{path}: {why}")));
        };
        let changed = now != *before;
        turn.set_settings(now);
        Ok(changed)
    }

    pub async fn import(
        &self,
        plan: &ImportPlan,
        choices: &ImportChoices,
        progress: &mut (dyn FnMut(usize, usize) + Send),
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Result<Imported, LibraryError> {
        let (hour, minute) = platform::clock::clock();
        let time = Some((hour as u8, minute as u8));
        zotero_import::apply(&self.library, plan, choices, Run { time, progress, stop }).await
    }

    pub async fn undo_import(&self) -> Result<Undone, LibraryError> {
        let last = self.library.settings().last_import_backup.clone();
        if last.is_empty() {
            let why = tr("There is no import to undo.", "Il n'y a pas d'import à annuler.");
            return Err(LibraryError::Invalid(why.into()));
        }
        zotero_import::undo(&self.library, &VaultPath::new(&last)?).await
    }

    pub fn extract(&self, note: &VaultPath) -> Result<ExtractSummary, LibraryError> {
        extract(&self.library, &Pdfium, note)
    }

    pub fn complete<'a>(&'a self, note: &VaultPath) -> BoxFuture<'a, Result<bool, LibraryError>> {
        let note = note.clone();
        async move { self.completer.complete(&note, Mode::Asked).await?.into_changed() }.boxed()
    }

    pub fn batch<'a>(&'a self, kindle: &'a CompleteKindle<'a>) -> BatchActions<'a> {
        BatchActions::new(&self.library, &*self.http).with_kindle(kindle)
    }

    pub fn round_trip<'a>(&'a self, ui: &'a dyn RoundTripUi) -> RoundTrip<'a> {
        let settings = self.library.settings();
        let folder = Path::new(settings.tablet_folder.trim());
        if folder.is_absolute() {
            store::clean::clean_folder(folder);
        }
        RoundTrip::new(&self.library, &self.computer, &Pdfium, &self.annotations, ui, &self.trips)
    }
}

struct Annotations(Library);

impl Extraction for Annotations {
    fn extract<'a>(
        &'a self,
        note: &'a VaultPath,
        pdf: &'a VaultPath,
        bytes: &'a [u8],
    ) -> BoxFuture<'a, Result<String, LibraryError>> {
        async move { extract_from(&self.0, &Pdfium, note, pdf, bytes).map(|done| describe_extraction(&done)) }.boxed()
    }
}
