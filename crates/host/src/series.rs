use std::sync::Arc;

use futures::{FutureExt, future::BoxFuture};
use library::{
    automatic::Mode,
    batch_actions::{BatchActions, CompleteKindle},
    completion::{Completed, Completer},
    library::{Kept, Library, TakenBack},
    traits::{Http, LibraryError},
};
use logic::path::VaultPath;

use crate::Shelf;

pub struct Series {
    pub library: Library,
    pub kept: Kept,
    completer: Completer,
    http: Arc<dyn Http>,
}

impl Series {
    pub async fn complete_asked(&self, note: &VaultPath) -> Result<Completed, LibraryError> {
        self.completer.complete(note, Mode::Asked).await
    }

    pub fn complete<'a>(&'a self, note: &VaultPath) -> BoxFuture<'a, Result<bool, LibraryError>> {
        let note = note.clone();
        async move { self.complete_asked(&note).await?.into_changed() }.boxed()
    }

    pub fn batch<'a>(&'a self, kindle: &'a CompleteKindle<'a>) -> BatchActions<'a> {
        BatchActions::new(&self.library, &*self.http).with_kindle(kindle)
    }
}

impl Shelf {
    pub fn series(&self) -> Series {
        let (library, kept) = self.library.keeping();
        let http = self.shared_http();
        Series { completer: Completer::new(library.clone(), http.clone()), library, kept, http }
    }

    pub async fn take_back(&self, kept: &Kept) -> Result<TakenBack, LibraryError> {
        let turn = self.library.exclusive().await?;
        self.made.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(kept.files());
        let done = kept.take_back(&turn);
        self.completer.leave(&done.restored);
        Ok(done)
    }
}
