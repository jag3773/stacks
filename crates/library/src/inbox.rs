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

    pub fn accepts(&self, file: &VaultPath) -> bool {
        let readable = file.is_note() || inbox_format(&file.extension()).is_some();
        readable && !file.is_hidden() && !file.name().starts_with("~$") && self.library.is_in_inbox(file)
    }

    fn is_automatic(&self) -> bool {
        let settings = self.library.settings();
        settings.app.automations && settings.process_inbox_automatically
    }

    fn is_waiting(&self, file: &VaultPath, mode: Mode) -> bool {
        self.accepts(file) && self.library.vault().exists(file) && (mode == Mode::Asked || self.is_automatic())
    }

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
            Err(LibraryError::NotFound(gone)) if gone == *file => Ok(Outcome::NotWaiting),
            done => done,
        }
    }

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

    pub fn items(&self) -> Result<Vec<VaultPath>, LibraryError> {
        let Some(folder) = self.library.inbox_folder() else { return Ok(Vec::new()) };
        let mut files = self.library.vault().list(&folder)?;
        files.retain(|f| self.accepts(f));
        Ok(files)
    }

    pub fn notice(&self, queue: &mut Settling, file: &VaultPath, event: Event, now_ms: u64) {
        if event == Event::Removed || !self.is_automatic() || !self.accepts(file) {
            queue.forget(file);
        } else if event == Event::Created || !file.is_note() || queue.is_arriving(file) {
            queue.changed(file, now_ms);
        }
    }

    pub fn at_start(&self, queue: &mut Settling, now_ms: u64) -> Result<(), LibraryError> {
        if self.is_automatic() {
            self.items()?.iter().for_each(|file| queue.found_at_start(file, now_ms));
        }
        Ok(())
    }
}
