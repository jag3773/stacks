//! What the panels read from the index and from the files, off the UI thread: the notes that link to the shown
//! one with their line, the notes whose text holds the words typed in the palette, the front matter of a list page.

use super::*;
use store::vault::stem;

/// The notes that link to `of`, by name, each with the first line that does.
#[derive(Default)]
pub(super) struct Backlinks {
    pub(super) of: Option<PathBuf>,
    pub(super) rows: Vec<(PathBuf, String)>,
    /// What was last asked, and the state of the index it was asked in.
    asked: Option<(PathBuf, u64)>,
    task: Option<Task<()>>,
}

/// The front matter of the notes of a list page, and when each note was written.
#[derive(Default)]
pub(super) struct Fronts {
    known: std::collections::HashMap<PathBuf, (SystemTime, Arc<str>)>,
    reading: bool,
}

impl Fronts {
    /// Empty until it is read.
    pub(super) fn of(&self, path: &Path) -> &str {
        self.known.get(path).map_or("", |(_, front)| front)
    }
}

/// Texts asked for the palette: it shows eight, once those already found by their name are left out.
const FOUND: usize = 16;

impl Shell {
    /// Asks the index what links to the note the panel follows, if it changed or if the index did.
    pub(super) fn load_backlinks(&mut self, cx: &mut Context<Self>) {
        let Some((index, of)) = self.indexing.index.clone().zip(self.nav.anchor().clone()) else { return };
        let asked = (of.clone(), self.indexing.state);
        if self.backlinks.asked.as_ref() == Some(&asked) {
            return;
        }
        self.backlinks.asked = Some(asked);
        self.backlinks.task = Some(cx.spawn(async move |this, cx| {
            let note = of.clone();
            let work = async move {
                let found = index.vault().relative(&note).map(|note| index.read(|index| index.backlinks(&note)));
                let mut rows: Vec<(PathBuf, String)> = Vec::new();
                for link in found.unwrap_or_default() {
                    let from = index.vault().absolute(&link.from);
                    if rows.last().is_none_or(|(last, _)| *last != from) {
                        rows.push((from, link.text));
                    }
                }
                rows.sort_by_cached_key(|(path, _)| stem(path).to_lowercase());
                rows
            };
            let rows = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                (this.backlinks.of, this.backlinks.rows) = (Some(of), rows);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Finds the notes whose text holds the words typed in the palette, and gives them to it.
    pub(super) fn search_for_palette(&mut self, query: String, cx: &mut Context<Self>) {
        let Some((index, palette)) = self.indexing.index.clone().zip(self.palette.clone()) else { return };
        self.palette_search = Some(cx.spawn(async move |_, cx| {
            let words = query.clone();
            let work = async move {
                let found = index.read(|index| index.search(&words, FOUND));
                found.into_iter().map(|hit| (index.vault().absolute(&hit.path), hit.snippet)).collect()
            };
            let found = cx.background_executor().spawn(work).await;
            palette.update(cx, |palette, cx| palette.set_found(&query, found, cx));
        }));
    }

    /// Reads the front matter of the notes the list pages show, those written since included.
    // ponytail: the notes are gone through at each change while a list page is open; a list of what changed if a
    // much bigger vault makes it felt.
    pub(super) fn load_fronts(&mut self, cx: &mut Context<Self>) {
        let lists: Vec<PathBuf> =
            self.panes.iter().filter_map(|pane| pane.listing()).map(|l| l.of().to_path_buf()).collect();
        if lists.is_empty() {
            self.fronts.known.clear();
            return;
        }
        if self.fronts.reading {
            return;
        }
        let old = |note: &&Note| self.fronts.known.get(&note.path).is_none_or(|(read, _)| *read != note.mtime);
        let shown = |note: &&Note| lists.iter().any(|of| listing::lists(of, note));
        let wanted: Vec<(PathBuf, SystemTime)> =
            self.notes.iter().filter(old).filter(shown).map(|note| (note.path.clone(), note.mtime)).collect();
        if wanted.is_empty() {
            return;
        }
        self.fronts.reading = true;
        cx.spawn(async move |this, cx| {
            let work = async move {
                let read = |(path, mtime): (PathBuf, SystemTime)| {
                    let text = fs::read_to_string(&path).unwrap_or_default();
                    (path, (mtime, Arc::from(&text[..markdown::front_matter(&text)])))
                };
                wanted.into_iter().map(read).collect::<Vec<_>>()
            };
            let read = cx.background_executor().spawn(work).await;
            this.update(cx, |this, cx| {
                this.fronts.reading = false;
                this.fronts.known.extend(read);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
