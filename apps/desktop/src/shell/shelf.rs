//! The research library of the open vault (`host::Shelf`), over the index the lists use: opened off the UI thread
//! once the vault is read, and told when another program changes its settings.

use std::collections::BTreeMap;

use super::*;
use ::library::traits::LibraryError;
use host::Shelf;
use library_settings::LibraryRow;
use store::VaultPath;

fn settings_unread() -> &'static str {
    tr("The library's settings were not read:", "Les réglages de la bibliothèque n'ont pas été lus :")
}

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
    /// The Stacks plugin for Obsidian is in the vault too.
    pub(super) plugin: bool,
    pub(super) jobs: library_jobs::Jobs,
    pub(super) auto: library_auto::Automation,
    pub(super) cites: library_cite::Cites,
    /// The citation style, kept ready once it was used. Only off the UI thread: the first use starts its engine.
    pub(super) citations: Arc<::library::citations::Citations>,
    pub(super) counts: library_places::Counts,
    /// What was tried in the inbox and stayed there, and why.
    pub(super) stayed: BTreeMap<VaultPath, String>,
    /// Settings being written, as they will be.
    pub(super) saving: Vec<(LibraryRow, String)>,
}

impl OpenLibrary {
    /// Why the settings of the file are not those in use.
    pub(super) fn fault(&self) -> Option<String> {
        self.fault.as_ref().map(|why| format!("{} {why}", settings_unread()))
    }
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
            let vault = index.clone();
            let look = async move { (look.await, host::plugin_installed(vault.vault())) };
            let (found, plugin) = cx.background_executor().spawn(look).await;
            this.update(cx, |this, cx| {
                if this.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, &index)) {
                    this.library.plugin = plugin;
                    this.library_found(found, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The library, or a message that says why it is not there.
    pub(super) fn shelf_or_say(&mut self, cx: &mut Context<Self>) -> Option<Arc<Shelf>> {
        if self.library.shelf.is_none() {
            match self.library.fault() {
                Some(why) => self.say(Tone::Failed, why, cx),
                None => {
                    let wait = tr(
                        "The vault is still being read: the library opens next",
                        "Lecture du coffre en cours : la bibliothèque s'ouvre ensuite",
                    );
                    self.say(Tone::Info, wait, cx);
                }
            }
        }
        self.library.shelf.clone()
    }

    /// The source whose note the active tab shows.
    pub(super) fn source_here(&self) -> Option<VaultPath> {
        let path = self.pane().path.as_ref().filter(|_| self.pane().shows_note())?;
        let shelf = self.library.shelf.as_ref()?;
        shelf.index().vault().relative(path).filter(|note| shelf.library.is_reference(note))
    }

    /// The app may file, complete, export or sync by itself. All that starts without a gesture asks here first:
    /// the library does not look at the setting everywhere.
    pub(super) fn may_automate(&self) -> bool {
        self.library.shelf.as_ref().is_some_and(|shelf| shelf.library.settings().app.automations)
    }

    /// `found`: the library, and whether it is another one or has other settings.
    fn library_found(&mut self, found: Result<(Arc<Shelf>, bool), LibraryError>, cx: &mut Context<Self>) {
        self.library.looking = false;
        let fault = match found {
            Ok((shelf, changed)) => {
                self.library.shelf = Some(shelf);
                self.library.auto.wake();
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
            self.say(Tone::Failed, format!("{} {why}", settings_unread()), cx);
        }
        self.library.fault = fault;
        if std::mem::take(&mut self.library.again) {
            self.follow_library(cx);
        }
    }
}
