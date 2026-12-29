//! Citing in a note: the sources that answer what is typed after `[@` or in « Insert citation », and the citation
//! written in the editor.

use std::sync::{Mutex, PoisonError};

use ::library::{
    citations::{library_sources, picker_refs},
    cite::{CiteChoice, CiteRef, search_refs},
    settings::Settings,
    traits::LibraryError,
};
use host::Shelf;
use store::VaultPath;

use super::*;
use crate::views::{
    editor::{Citable, Cited},
    library::cite_suggest::{Cite, CiteEvent},
};

/// Sources offered under the cursor, and in the dialog.
const OFFERED: usize = 8;
const LISTED: usize = 50;

/// The sources as a search reads them, and what they were read from: the state of the index and the settings.
type Known = Option<(u64, Arc<Settings>, Arc<Vec<CiteRef>>)>;

#[derive(Default)]
pub(super) struct Cites {
    /// Read when a citation is first typed, and again once something changed. Only off the UI thread.
    known: Arc<Mutex<Known>>,
    /// The search for what is typed in a note: the next one takes its place.
    asking: Option<Task<()>>,
}

/// The sources that answer `query`, the best first, linked as from the note `from`.
// ponytail: all the references are read again after any change of the vault, off the UI thread; keep those of the
// notes that did not change if a library is so large that the list comes late.
fn look_for(
    shelf: &Shelf,
    known: &Mutex<Known>,
    state: u64,
    query: &str,
    limit: usize,
    from: &VaultPath,
) -> Result<Vec<Citable>, LibraryError> {
    let library = &shelf.library;
    let settings = library.settings();
    // Two searches at once wait for one reading.
    let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = known.as_ref().filter(|(at, with, _)| *at == state && Arc::ptr_eq(with, &settings));
    let refs = match fresh {
        Some((_, _, refs)) => refs.clone(),
        None => {
            let refs = Arc::new(picker_refs(&library_sources(library)?, &settings.property_names));
            *known = Some((state, settings, refs.clone()));
            refs
        }
    };
    drop(known);
    let source = |found: &CiteRef| Citable {
        key: found.key.clone(),
        title: found.title.clone(),
        authors: found.authors.clone(),
        year: found.year.clone(),
        link: library.link_path(&found.path, from, false),
    };
    Ok(search_refs(&refs, query, limit).into_iter().map(source).collect())
}

impl Shell {
    fn find_sources(
        &self,
        shelf: &Arc<Shelf>,
        query: String,
        limit: usize,
        window: &Window,
        cx: &mut Context<Self>,
        end: impl FnOnce(&mut Shell, Result<Vec<Citable>, LibraryError>, &mut Context<Shell>) + 'static,
    ) -> Task<()> {
        let (known, state) = (self.library.cites.known.clone(), self.indexing.state);
        // A note without a name yet is at the root.
        let from = self.pane().path.as_ref().and_then(|path| shelf.index().vault().relative(path)).unwrap_or_default();
        let work = move |shelf: Arc<Shelf>| async move { look_for(&shelf, &known, state, &query, limit, &from) };
        self.ask_library(
            shelf,
            window,
            cx,
            move |shelf| Box::pin(work(shelf)),
            move |this, found, _, cx| end(this, found, cx),
        )
    }

    /// Text was typed in the note of the pane: the sources that answer it, if it is a citation.
    pub(super) fn offer_sources(&mut self, window: &Window, cx: &mut Context<Self>) {
        let editor = self.pane().editor.clone();
        let query = editor.read(cx).cite_query().map(String::from);
        let (Some(query), Some(shelf)) = (query, self.library.shelf.clone()) else {
            self.library.cites.asking = None;
            return;
        };
        let settings = shelf.library.settings();
        let (format, ask, asked) = (settings.cite_format, settings.cite_ask_locator, query.clone());
        let task = self.find_sources(&shelf, query, OFFERED, window, cx, move |_, found, cx| {
            // A library that cannot be read says so where it is asked for, not at each letter.
            let sources = found.unwrap_or_default();
            editor.update(cx, |editor, cx| editor.set_cited(Cited { query: asked, sources, format, ask }, cx));
        });
        self.library.cites.asking = Some(task);
    }

    /// « Insert citation », at the cursor of the note.
    pub(super) fn insert_citation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.shelf_or_say(cx) else { return };
        if !self.pane().shows_note() {
            let first = tr("Open the note to cite in first", "Ouvrez d'abord la note où citer");
            return self.say(Tone::Info, first, cx);
        }
        let (theme, ask) = (self.theme, shelf.library.settings().cite_ask_locator);
        let view = cx.new(|cx| Cite::new(ask, theme, window, cx));
        self.show_cite(&view, false, window, cx);
        self.search_cite(&view, window, cx);
    }

    /// The page of a source chosen under the cursor.
    pub(super) fn locate_source(&mut self, source: &Citable, window: &mut Window, cx: &mut Context<Self>) {
        let theme = self.theme;
        let view = cx.new(|cx| Cite::page_of(source.clone(), theme, window, cx));
        self.show_cite(&view, true, window, cx);
    }

    /// `typing`: for what is typed after `[@`.
    fn show_cite(&mut self, view: &Entity<Cite>, typing: bool, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.pane().editor.clone();
        cx.subscribe_in(view, window, move |this, view, event, window, cx| match event {
            CiteEvent::Search => this.search_cite(view, window, cx),
            CiteEvent::Insert(choices) => {
                this.close_dialog(window, cx);
                this.cite_in(&editor, choices, typing, cx);
            }
            CiteEvent::Cancel => this.close_dialog(window, cx),
        })
        .detach();
        self.show_dialog(view, window, cx);
    }

    fn search_cite(&mut self, view: &Entity<Cite>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.clone() else { return };
        let query = view.read(cx).query(cx);
        let (asked, open) = (query.clone(), view.downgrade());
        let task = self.find_sources(&shelf, query, LISTED, window, cx, move |_, found, cx| {
            open.update(cx, |view, cx| match found {
                Ok(found) => view.answer(asked, found, cx),
                Err(why) => view.step = crate::views::library::dialog::Step::Failed(why.to_string()),
            })
            .ok();
        });
        view.update(cx, |view, _| view.asking = Some(task));
    }

    /// Writes the citation in the note as the settings say.
    fn cite_in(&mut self, editor: &Entity<Editor>, choices: &[CiteChoice], typing: bool, cx: &mut Context<Self>) {
        let Some(shelf) = self.library.shelf.as_ref() else { return };
        let format = shelf.library.settings().cite_format;
        editor.update(cx, |editor, cx| editor.cite(choices, format, typing, cx));
    }
}
