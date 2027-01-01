//! A series of edits that « Undo » takes back in one go.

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

/// The library, by a handle that keeps what it does.
pub struct Series {
    pub library: Library,
    pub kept: Kept,
    completer: Completer,
    http: Arc<dyn Http>,
}

impl Series {
    /// `Shelf::complete`, kept, with what it came to.
    pub async fn complete_asked(&self, note: &VaultPath) -> Result<Completed, LibraryError> {
        self.completer.complete(note, Mode::Asked).await
    }

    /// The same as one item of a batch.
    pub fn complete<'a>(&'a self, note: &VaultPath) -> BoxFuture<'a, Result<bool, LibraryError>> {
        let note = note.clone();
        async move { self.complete_asked(&note).await?.into_changed() }.boxed()
    }

    /// `Shelf::batch`, kept. `kindle` is always `|note: &VaultPath| series.complete(note)`.
    pub fn batch<'a>(&'a self, kindle: &'a CompleteKindle<'a>) -> BatchActions<'a> {
        BatchActions::new(&self.library, &*self.http).with_kindle(kindle)
    }
}

impl Shelf {
    /// Starts a series. What it did stays in its `kept`.
    pub fn series(&self) -> Series {
        let (library, kept) = self.library.keeping();
        let http = self.shared_http();
        Series { completer: Completer::new(library.clone(), http.clone()), library, kept, http }
    }

    /// Takes a series back. A note that waits for a lookup again is not completed by itself: that is what was
    /// undone.
    pub async fn take_back(&self, kept: &Kept) -> Result<TakenBack, LibraryError> {
        let turn = self.library.exclusive().await?;
        // Before the write, as for an expansion: the PDF given back is no news to take highlights from.
        self.made.lock().unwrap_or_else(std::sync::PoisonError::into_inner).extend(kept.files());
        let done = kept.take_back(&turn);
        self.completer.leave(&done.restored);
        Ok(done)
    }
}
