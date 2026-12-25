//! Completing a note that is in the library but not yet a reference: one whose DOI, ISBN or URL was just
//! typed, or one the Kindle Highlights plugin wrote.

use std::{
    collections::BTreeMap,
    sync::{Arc, PoisonError},
};

use futures::{
    future::{BoxFuture, FutureExt},
    lock::Mutex,
};
use logic::{lang::tr, path::VaultPath};

use crate::{
    automatic::{Event, Mode, Settling},
    identifiers::Identifier,
    js::trim,
    kindle::{KindleBook, add_kindle_highlights, from_kindle, kindle_authors, kindle_book, same_book},
    library::{Completion, Library, Properties, Sought},
    metadata::lookup::{lookup, lookup_book_by_title},
    network::NetworkTracker,
    properties::PropertyKey,
    settings::Settings,
    text::as_text,
    traits::{Http, LibraryError},
};

/// What completing a note came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Completed {
    /// Filled from `source`, and named. A Kindle note may have left the only folder its plugin looks in.
    Done {
        note: VaultPath,
        source: String,
        left_kindle_folder: bool,
    },
    /// Named from its own properties, without a lookup.
    Local(VaultPath),
    /// The highlights of a Kindle note went into this reference. It follows them into the Kindle plugin's
    /// folder only when that is `in_library`.
    Merged {
        note: VaultPath,
        title: String,
        in_library: bool,
    },

    // In all of the following the note stays as it is.
    /// The library has the source `wanted`.
    Duplicate {
        note: VaultPath,
        wanted: String,
    },
    NotFound(String),
    /// The services did not answer, or asked to come back later.
    Unreachable(String),
    /// The note is no longer what was looked up.
    Stale,
    /// Nothing to do for an automatic completion.
    NotWaiting,
}

/// What a note is looked up by.
struct Asked {
    id: Option<Identifier>,
    kindle: Option<KindleBook>,
    has_citekey: bool,
}

/// Clones share the queue in which notes are looked up one at a time.
#[derive(Clone)]
pub struct Completer {
    library: Library,
    http: Arc<dyn Http>,
    /// A first Kindle sync, or a folder moved into the library, asks for many notes at once.
    turn: Arc<Mutex<()>>,
    /// The text of the notes whose completion was undone.
    left: Arc<std::sync::Mutex<BTreeMap<VaultPath, String>>>,
}

impl Completer {
    pub fn new(library: Library, http: Arc<dyn Http>) -> Completer {
        Completer { library, http, turn: Arc::default(), left: Arc::default() }
    }

    /// Read from the note itself: the index may not show the last edit.
    fn asked(&self, note: &VaultPath) -> Result<Asked, LibraryError> {
        let p: Properties = self.library.read_properties(note)?;
        Ok(Asked {
            id: self.library.identifier_in(&p),
            kindle: kindle_book(p.as_slice()),
            has_citekey: !trim(&as_text(p.get(&self.library.prop(PropertyKey::Citekey)))).is_empty(),
        })
    }

    fn may_complete(&self, note: &VaultPath, asked: &Asked) -> bool {
        let settings = self.library.settings();
        settings.app.automations
            && settings.complete_on_property_edit
            && self.library.is_reference(note)
            && !asked.has_citekey
            && (asked.id.is_some() || asked.kindle.is_some())
    }

    /// The program may complete the note by itself: the option is on, and the note is in the library, has
    /// something to be looked up by, and no citekey yet.
    pub fn awaits(&self, note: &VaultPath) -> bool {
        self.library.is_reference(note)
            && self.asked(note).is_ok_and(|asked| self.may_complete(note, &asked))
            && !self.is_left(note)
    }

    /// Their completion was undone: the program does not do it again by itself while they say what they say now.
    pub fn leave(&self, notes: &[VaultPath]) {
        let read = |note: &VaultPath| Some((note.clone(), self.library.vault().read(note).ok()?));
        let mut left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.extend(notes.iter().filter_map(read));
    }

    fn is_left(&self, note: &VaultPath) -> bool {
        let left = self.left.lock().unwrap_or_else(PoisonError::into_inner);
        left.get(note).is_some_and(|text| self.library.vault().read(note).is_ok_and(|now| now == *text))
    }

    /// Tells the queue what the watcher saw of any file of the vault.
    pub fn notice(&self, queue: &mut Settling, note: &VaultPath, event: Event, now_ms: u64) {
        if event != Event::Removed && self.awaits(note) {
            queue.changed(note, now_ms);
        } else {
            queue.forget(note);
        }
    }

    /// Looks the note up and fills it. An automatic completion leaves a note whose source is in the library;
    /// the command, `Mode::Asked`, completes it all the same.
    pub async fn complete(&self, note: &VaultPath, mode: Mode) -> Result<Completed, LibraryError> {
        if mode == Mode::Automatic && !self.awaits(note) {
            return Ok(Completed::NotWaiting);
        }
        let first = self.asked(note)?;
        if first.id.is_none() && first.kindle.is_none() {
            return self.complete_locally(note).await;
        }
        let _turn = match mode == Mode::Automatic || first.kindle.is_some() {
            true => Some(self.turn.lock().await),
            false => None,
        };
        self.library.assert_active()?;
        // It may have waited long for its turn.
        let asked = self.asked(note)?;
        if mode == Mode::Automatic && !self.may_complete(note, &asked) {
            return Ok(Completed::NotWaiting);
        }
        self.look_up_and_file(note, asked, mode).await
    }

    /// The command as one item of a batch, automatic completion being on or not: `BatchActions::with_kindle`
    /// takes `&|note: &VaultPath| completer.complete_in_batch(note)`.
    pub fn complete_in_batch(&self, note: &VaultPath) -> BoxFuture<'static, Result<bool, LibraryError>> {
        let (completer, note) = (self.clone(), note.clone());
        async move { completer.complete(&note, Mode::Asked).await?.into_changed() }.boxed()
    }

    async fn look_up_and_file(&self, note: &VaultPath, asked: Asked, mode: Mode) -> Result<Completed, LibraryError> {
        let (library, options) = (&self.library, self.library.lookup_options());
        let net = NetworkTracker::new(&*self.http);
        let mut data = match &asked.id {
            Some(id) => lookup(id, &net, library.clock(), &options).await.data,
            None => None,
        };
        if let Some(book) = &asked.kindle {
            let is_known = |d: &Option<_>| d.as_ref().is_some_and(is_identified);
            if !is_known(&data) {
                let authors = kindle_authors(&book.author);
                let found = lookup_book_by_title(&book.title, &authors, &net, library.clock(), &options).await.data;
                data = found.or(data);
            }
            // Completed now, the note would keep Amazon's title for good.
            if !is_known(&data) && net.incomplete() {
                return Ok(Completed::Unreachable(book.title.clone()));
            }
            data.get_or_insert_with(|| from_kindle(book));
        }
        let title = asked.kindle.as_ref().map(|book| book.title.clone());
        let wanted = asked.id.as_ref().map(|id| id.value.clone()).or_else(|| title.clone()).unwrap_or_default();
        let Some(data) = data else {
            return Ok(if net.unreachable() { Completed::Unreachable(wanted) } else { Completed::NotFound(wanted) });
        };

        let library = library.exclusive().await?;
        let now = match self.asked(note) {
            Err(LibraryError::NotFound(_)) => return Ok(Completed::Stale),
            now => now?,
        };
        let is_same = now.id == asked.id && now.kindle == asked.kindle;
        if !is_same || mode == Mode::Automatic && !self.may_complete(note, &now) {
            return Ok(Completed::Stale);
        }
        let in_library = library.is_reference(note);
        let mut known = library.find_existing_on_disk(&Sought::from(&data), Some(note))?;
        if let (None, Some(book)) = (&known, &asked.kindle) {
            known = library.find_same_book(|title, families| same_book(book, title, families), Some(note))?;
        }
        match (known, title) {
            (Some(known), Some(title)) => {
                let note = library.adopt_kindle_note(note, &known, add_kindle_highlights)?;
                return Ok(Completed::Merged { note, title, in_library });
            }
            (Some(note), None) if mode == Mode::Automatic => return Ok(Completed::Duplicate { note, wanted }),
            _ => {}
        }
        let settings = library.settings();
        let what = Completion { data: Some(&data), status: Some(&settings.default_status), ..Completion::default() };
        let note = library.complete(note, &what)?;
        let left_kindle_folder = asked.kindle.is_some() && !in_library;
        Ok(Completed::Done { note, source: data.source, left_kindle_folder })
    }

    /// Gives a note without an identifier its citekey and its name, from its own properties.
    async fn complete_locally(&self, note: &VaultPath) -> Result<Completed, LibraryError> {
        let library = self.library.exclusive().await?;
        let settings = library.settings();
        if !library.is_reference(note) {
            return Err(LibraryError::Invalid(format!(
                "{} {} {}",
                tr("Move the note into", "Déplacez la note dans"),
                settings.references_folder,
                tr("first, or add an ISBN, DOI or URL.", "d'abord, ou ajoutez un ISBN, un DOI ou une adresse web.")
            )));
        }
        let title = as_text(library.read_properties(note)?.get(settings.prop(PropertyKey::Title)));
        if trim(&title).is_empty() {
            let why = tr(
                "Add a title (and ideally authors and a year) first.",
                "Ajoutez d'abord un titre (et si possible les auteurs et l'année).",
            );
            return Err(LibraryError::Invalid(why.to_string()));
        }
        let what = Completion { status: Some(&settings.default_status), ..Completion::default() };
        library.complete(note, &what).map(Completed::Local)
    }
}

/// A catalogue knows the book: it has an ISBN or a date.
fn is_identified(data: &crate::metadata::types::ReferenceData) -> bool {
    data.isbn.is_some() || data.date.is_some()
}

impl Completed {
    /// It may succeed later without the note changing. For `Settling::finished`.
    pub fn is_worth_retrying(&self) -> bool {
        matches!(self, Completed::Unreachable(_))
    }

    /// As one item of a batch: whether the note changed, or why it could not be done.
    pub fn into_changed(self) -> Result<bool, LibraryError> {
        match self {
            Completed::Done { .. } | Completed::Local(_) | Completed::Merged { .. } => Ok(true),
            Completed::NotWaiting => Ok(false),
            failed => Err(LibraryError::Invalid(failed.message(&Settings::default()).unwrap_or_default())),
        }
    }

    /// What to tell the user; `None` when there is nothing to say.
    pub fn message(&self, settings: &Settings) -> Option<String> {
        let folder = &settings.references_folder;
        Some(match self {
            Completed::Done { note, source, left_kindle_folder } => {
                let done =
                    format!("{} {} ({} {source}).", tr("Completed", "Complété :"), note.stem(), tr("from", "d'après"));
                let moved = tr(
                    "out of the Kindle plugin's folder, so the Kindle plugin will write a new note for it on its next sync.",
                    "hors du dossier de l'extension Kindle, qui lui écrira donc une nouvelle note à sa prochaine synchronisation.",
                );
                match left_kindle_folder {
                    true => format!("{done} {} {folder}, {moved}", tr("It moved into", "La note est maintenant dans")),
                    false => done,
                }
            }
            Completed::Local(note) => {
                format!("{} {}", note.stem(), tr("is ready, without a lookup.", "est prête, sans recherche."))
            }
            Completed::Merged { note, title, in_library } => {
                let (added, to) =
                    (tr("Added the Kindle highlights for", "Surlignages Kindle ajoutés :"), tr("to", "dans"));
                let done = format!("{added} {title} {to} {}.", note.stem());
                let (outside, stays, lost) = (
                    tr("The Kindle note was outside", "La note Kindle était hors de"),
                    tr("so", "donc"),
                    tr(
                        "stays where it is and the Kindle plugin won't find it on its next sync.",
                        "reste où elle est et l'extension Kindle ne la trouvera pas à sa prochaine synchronisation.",
                    ),
                );
                if *in_library { done } else { format!("{done} {outside} {folder}, {stays} {} {lost}", note.stem()) }
            }
            Completed::Duplicate { note, wanted } => format!(
                "{wanted} {} {}.",
                tr("is already in your library as", "est déjà dans votre bibliothèque :"),
                note.stem()
            ),
            Completed::NotFound(wanted) => format!("{} {wanted}.", tr("Nothing found for", "Rien trouvé pour")),
            Completed::Unreachable(wanted) => format!(
                "{} {wanted} {}",
                tr("Couldn't look up", "Recherche impossible pour"),
                tr(
                    "(offline, or the service asked to wait). Left as it is.",
                    "(hors ligne, ou le service demande d'attendre). Laissé tel quel."
                )
            ),
            Completed::Stale => tr(
                "The note changed during its lookup; left as it is.",
                "La note a changé pendant sa recherche ; laissée telle quelle.",
            )
            .to_string(),
            Completed::NotWaiting => return None,
        })
    }
}
