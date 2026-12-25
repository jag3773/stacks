//! The research library of the open vault (`host::Shelf`), over the index the lists use: opened off the UI thread
//! once the vault is read, and told when another program changes its settings.

use super::*;
use ::library::traits::LibraryError;
use host::Shelf;

/// The library of the open vault.
#[derive(Default)]
pub(super) struct OpenLibrary {
    /// `None` until the vault is read, and while the settings cannot be.
    pub(super) shelf: Option<Arc<Shelf>>,
    /// A look at the settings is under way, and another one was asked for since.
    looking: bool,
    again: bool,
    /// Why the settings could not be read the last time: said once.
    fault: Option<String>,
}

impl Shell {
    /// Opens the library, or takes in its settings if another program changed them. One look at a time.
    pub(super) fn follow_library(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone().filter(|_| !self.scanning) else { return };
        if std::mem::replace(&mut self.library.looking, true) {
            self.library.again = true;
            return;
        }
        let known = self.library.shelf.clone();
        cx.spawn(async move |this, cx| {
            let over = index.clone();
            let look = async move {
                match known {
                    // It waits for what the library is writing.
                    Some(shelf) => shelf.settings_changed().await.map(|changed| (shelf, changed)),
                    None => Shelf::over(over).map(|shelf| (Arc::new(shelf), true)),
                }
            };
            let found = cx.background_executor().spawn(look).await;
            this.update(cx, |this, cx| {
                if this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                    this.library_found(found, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// `found`: the library, and whether it is another one or has other settings.
    fn library_found(&mut self, found: Result<(Arc<Shelf>, bool), LibraryError>, cx: &mut Context<Self>) {
        self.library.looking = false;
        let fault = match found {
            Ok((shelf, changed)) => {
                self.library.shelf = Some(shelf);
                // Not at each look: a redraw for nothing.
                if changed {
                    cx.notify();
                }
                None
            }
            Err(e) => Some(e.to_string()),
        };
        if fault != self.library.fault
            && let Some(why) = &fault
        {
            let what =
                tr("The library's settings were not read:", "Les réglages de la bibliothèque n'ont pas été lus :");
            self.say(Tone::Failed, format!("{what} {why}"), cx);
        }
        self.library.fault = fault;
        if std::mem::take(&mut self.library.again) {
            self.follow_library(cx);
        }
    }
}
