//! The library of a vault, ready to use.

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
    extract::{ExtractSummary, describe_extraction, extract},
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

/// The library of one vault with what it needs of the computer. What only needs a `Library` (`file_import::plan`,
/// `zotero_import::plan`, `maintenance`, `merge`, `cite`) takes `library`.
pub struct Shelf {
    pub library: Library,
    pub inbox: Inbox,
    pub completer: Completer,
    pub full_text: FullText,
    index: Arc<VaultIndex>,
    http: Arc<dyn Http>,
    pub(crate) computer: Computer,
    annotations: Annotations,
    /// One round trip at a time.
    trips: Mutex<()>,
    moves: Moves,
    /// What the user's command made of the vault's PDFs, by its hash (`is_ours`).
    pub(crate) made: std::sync::Mutex<BTreeMap<VaultPath, String>>,
}

/// The Stacks plugin for Obsidian is installed in the vault: the app's automations then start off, for both
/// would act on the same files. `settings::load` asks the same.
pub fn plugin_installed(vault: &Vault) -> bool {
    VaultPath::new(PLUGIN_FOLDER).is_ok_and(|folder| vault.exists(&folder))
}

impl Shelf {
    /// Opens the vault at `root` with an index of its own, brought up to date: the first time, the whole vault
    /// is read.
    pub fn open(root: &Path) -> Result<Shelf, LibraryError> {
        let index = VaultIndex::open(root).map_err(refused)?;
        index.catch_up().map_err(refused)?;
        Shelf::over(Arc::new(index))
    }

    /// The library over an index the program already has, and keeps up to date.
    pub fn over(index: Arc<VaultIndex>) -> Result<Shelf, LibraryError> {
        Shelf::with_network(index, Arc::new(Web::new()))
    }

    /// `over`, with another network.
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

    /// The files the library gave another name and `take_moves` did not give yet, oldest first. A program with
    /// one of them open asks before it writes, once it holds the index (`VaultIndex::hold`): the new name is
    /// then in the list.
    pub fn moves(&self) -> Vec<(VaultPath, VaultPath)> {
        self.moves.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn has_moves(&self) -> bool {
        !self.moves.lock().unwrap_or_else(PoisonError::into_inner).is_empty()
    }

    /// `moves`, given once.
    pub fn take_moves(&self) -> Vec<(VaultPath, VaultPath)> {
        std::mem::take(&mut *self.moves.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Looks a source up by its identifier, as the settings ask. `Exclusive::add` then makes its note.
    pub async fn look_up(&self, id: &Identifier) -> LookupResult {
        lookup(id, &*self.http, self.library.clock(), &self.lookup_options()).await
    }

    /// Looks a book up by its title and its first author, for a source whose identifier nobody has at hand.
    pub async fn look_up_book(&self, title: &str, author: &str) -> LookupResult {
        let authors = [author.to_string()];
        lookup_book_by_title(title, &authors, &*self.http, self.library.clock(), &self.lookup_options()).await
    }

    fn lookup_options(&self) -> LookupOptions {
        let mailto = self.library.settings().crossref_mailto.trim().to_string();
        LookupOptions { crossref_mailto: Some(mailto).filter(|m| !m.is_empty()), ..Default::default() }
    }

    /// Takes in `.stacks/library.json`, which another program changed: for the app's watcher, or before a
    /// request. Says whether a setting is another one. A file that is not settings is an error, and those in
    /// use stay.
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

    /// Carries out the plan of an import. `progress` is told how many notes are done, of how many, and the
    /// import ends before the next note once `stop` says yes.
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

    /// Undoes the last import, whichever file it was of.
    pub async fn undo_import(&self) -> Result<Undone, LibraryError> {
        let last = self.library.settings().last_import_backup.clone();
        if last.is_empty() {
            let why = tr("There is no import to undo.", "Il n'y a pas d'import à annuler.");
            return Err(LibraryError::Invalid(why.into()));
        }
        zotero_import::undo(&self.library, &VaultPath::new(&last)?).await
    }

    /// Writes the annotations of a note's PDF in the note.
    pub fn extract(&self, note: &VaultPath) -> Result<ExtractSummary, LibraryError> {
        extract(&self.library, &Pdfium, note, None)
    }

    /// Completes one note, as a batch does: whether it changed.
    pub fn complete<'a>(&'a self, note: &VaultPath) -> BoxFuture<'a, Result<bool, LibraryError>> {
        let note = note.clone();
        async move { self.completer.complete(&note, Mode::Asked).await?.into_changed() }.boxed()
    }

    /// The actions on many notes. `kindle` completes the notes of the Kindle plugin, and is always
    /// `|note: &VaultPath| shelf.complete(note)`: only the caller can keep it as long as the batch.
    pub fn batch<'a>(&'a self, kindle: &'a CompleteKindle<'a>) -> BatchActions<'a> {
        BatchActions::new(&self.library, &*self.http).with_kindle(kindle)
    }

    /// The round trip with the tablet folder of the settings. `ui` tells the user, and asks when both copies
    /// of a PDF changed. What a killed write left in that folder goes first: a sync would send it on.
    pub fn round_trip<'a>(&'a self, ui: &'a dyn RoundTripUi) -> RoundTrip<'a> {
        let settings = self.library.settings();
        let folder = Path::new(settings.tablet_folder.trim());
        if folder.is_absolute() {
            store::clean::clean_folder(folder);
        }
        RoundTrip::new(&self.library, &self.computer, &Pdfium, &self.annotations, ui, &self.trips)
    }
}

/// Extraction as the last step of a round trip.
struct Annotations(Library);

impl Extraction for Annotations {
    fn extract<'a>(&'a self, note: &'a VaultPath, pdf: &'a [u8]) -> BoxFuture<'a, Result<String, LibraryError>> {
        async move { extract(&self.0, &Pdfium, note, Some(pdf)).map(|done| describe_extraction(&done)) }.boxed()
    }
}
