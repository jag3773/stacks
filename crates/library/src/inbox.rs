//! The inbox: files and web clips dropped in one folder, each made into a reference or attached to the one
//! it belongs to.
//!
//! A file is moved only once everything about it is known: while the network is down, while it is still
//! being written, when it is a PDF that cannot be read, or when the library has it already, it stays where
//! it is. Lookups are made before the library is taken for oneself, and what they were made from is read again
//! right before writing.

mod clip;
mod file;
mod outcome;

use std::sync::Arc;

use logic::path::VaultPath;

pub use clip::{fill_from_catalog, fill_from_clip, from_clip};
pub use file::{fill_from_file, from_file};
pub use outcome::{Outcome, Tally};

use crate::{
    automatic::{Event, Mode, Settling},
    formats::inbox_format,
    library::Library,
    pdf::PdfReader,
    traits::{Http, LibraryError},
};

/// Clones share the library, the network and the reader.
#[derive(Clone)]
pub struct Inbox {
    library: Library,
    http: Arc<dyn Http>,
    pdf: Arc<dyn PdfReader>,
}

impl Inbox {
    pub fn new(library: Library, http: Arc<dyn Http>, pdf: Arc<dyn PdfReader>) -> Inbox {
        Inbox { library, http, pdf }
    }

    /// The file is one the inbox files. Word keeps a `~$name.docx` beside a document that is open.
    pub fn accepts(&self, file: &VaultPath) -> bool {
        let readable = file.is_note() || inbox_format(&file.extension()).is_some();
        readable && !file.is_hidden() && !file.name().starts_with("~$") && self.library.is_in_inbox(file)
    }

    /// The program may file what arrives without being asked.
    fn is_automatic(&self) -> bool {
        let settings = self.library.settings();
        settings.app.automations && settings.process_inbox_automatically
    }

    /// The file is there, in the inbox, and may be filed.
    fn is_waiting(&self, file: &VaultPath, mode: Mode) -> bool {
        self.accepts(file) && self.library.vault().exists(file) && (mode == Mode::Asked || self.is_automatic())
    }

    /// Files one item. `Mode::Asked`, a command, also files a file that looks incomplete, unless it is
    /// empty or was written less than a minute ago.
    ///
    /// It reads the file while it runs, which is slow for a long PDF: call it off the interface's thread.
    pub async fn process(&self, file: &VaultPath, mode: Mode) -> Result<Outcome, LibraryError> {
        self.library.assert_active()?;
        if !self.is_waiting(file, mode) {
            return Ok(Outcome::NotWaiting);
        }
        let done = match inbox_format(&file.extension()) {
            Some(format) => self.process_file(file, format, mode).await,
            None => self.process_note(file, mode).await,
        };
        match done {
            // It left between two steps: a sync or the user took it.
            Err(LibraryError::NotFound(gone)) if gone == *file => Ok(Outcome::NotWaiting),
            done => done,
        }
    }

    /// Files everything in the inbox, one item after the other, and gives each outcome to `each`. Only a
    /// library that is stopped ends it early.
    pub async fn process_all(
        &self,
        mode: Mode,
        mut each: impl FnMut(&VaultPath, &Result<Outcome, LibraryError>),
    ) -> Result<Tally, LibraryError> {
        let files = self.items()?;
        let mut tally = Tally { done: 0, total: files.len() };
        for file in &files {
            self.library.assert_active()?;
            let done = self.process(file, mode).await;
            tally.done += usize::from(done.as_ref().is_ok_and(|done| done.note().is_some()));
            each(file, &done);
        }
        Ok(tally)
    }

    /// What is in the inbox now, in path order.
    pub fn items(&self) -> Result<Vec<VaultPath>, LibraryError> {
        let Some(folder) = self.library.inbox_folder() else { return Ok(Vec::new()) };
        let mut files = self.library.vault().list(&folder)?;
        files.retain(|f| self.accepts(f));
        Ok(files)
    }

    /// Tells the queue what the watcher saw of any file of the vault. A note that waits in the inbox is not
    /// looked up again each time it is edited; a file is, since it may just have become whole.
    pub fn notice(&self, queue: &mut Settling, file: &VaultPath, event: Event, now_ms: u64) {
        if event == Event::Removed || !self.is_automatic() || !self.accepts(file) {
            queue.forget(file);
        } else if event == Event::Created || !file.is_note() || queue.is_arriving(file) {
            queue.changed(file, now_ms);
        }
    }

    /// Queues what arrived while the app was closed, and what was left to retry.
    pub fn at_start(&self, queue: &mut Settling, now_ms: u64) -> Result<(), LibraryError> {
        if self.is_automatic() {
            self.items()?.iter().for_each(|file| queue.found_at_start(file, now_ms));
        }
        Ok(())
    }
}
