//! The documents of the vault (PDF, books, slides) in the vault search: read in the background by `host`, found under
//! the notes, and what of them cannot be searched.

use std::{
    ops::Range,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};

use super::*;
use gpui::Task;
use host::{CaughtUp, FoundDocument, Unsearched, VaultIndex, catch_up_documents, find_in_documents, unsearched};
use logic::{documents::Wanted, search::FindOptions};
use search::Group;
use store::{StoreError, VaultPath};

mod said;

/// Between two looks at how far the reading is.
const TICK: Duration = Duration::from_millis(500);
/// While the documents are read, a search is done again after so many of these looks.
const TICKS: usize = 6;
/// Before asking again whether another program is done reading them.
const ELSEWHERE: Duration = Duration::from_secs(30);

/// The reading of the documents of the open vault. Dropped with it, which stops it.
#[derive(Default)]
pub(super) struct DocumentReading {
    running: bool,
    /// The vault changed since it started: compared again once it is over.
    again: bool,
    stop: Arc<AtomicBool>,
    /// Documents read, of those that were new.
    pub(super) progress: Option<(usize, usize)>,
    /// Counts what was read: what was found before is out of date.
    pub(super) state: u64,
    pub(super) left: Unsearched,
    trouble: Option<String>,
    /// Asks again once another program may be done.
    retry: Option<Task<()>>,
}

impl Drop for DocumentReading {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The search in the documents, beside the one in the notes.
#[derive(Default)]
pub(super) struct DocumentFind {
    asked: Option<(String, FindOptions)>,
    /// The search whose documents are listed.
    shown: Option<(String, FindOptions)>,
    seen: u64,
    pub(super) busy: Option<Task<()>>,
    /// Why the last search failed. It is done again once what was read changes, or another is typed.
    trouble: Option<String>,
    stop: Arc<AtomicBool>,
}

impl DocumentFind {
    /// The documents listed are not those of the last search.
    pub(super) fn is_behind(&self) -> bool {
        self.shown != self.asked
    }
}

/// What Obsidian leaves out of its searches is left out here.
fn kept(habits: &logic::obsidian::Habits, path: &VaultPath) -> bool {
    !habits.excludes(path.as_str())
}

impl Shell {
    /// Has the new documents read, off the UI thread, one reading at a time.
    pub(super) fn read_documents(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.indexing.index.clone() else { return };
        let reading = &mut self.indexing.documents;
        if reading.running {
            reading.again = true;
            return;
        }
        (reading.running, reading.again) = (true, false);
        let (stop, habits) = (reading.stop.clone(), (*self.habits).clone());
        let told = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        self.follow_reading(index.clone(), told.clone(), cx);
        cx.spawn(async move |this, cx| {
            let work = index.clone();
            let done = cx.background_executor().spawn(async move {
                let done = catch_up_documents(&work, &mut |at, total| {
                    told[0].store(at, Ordering::Relaxed);
                    told[1].store(total, Ordering::Relaxed);
                    !stop.load(Ordering::Relaxed)
                })?;
                let left = unsearched(&work, &|path| kept(&habits, path))?;
                Ok::<_, StoreError>((done, left))
            });
            let done = done.await;
            this.update(cx, |this, cx| {
                if !this.reads_for(&index) {
                    return;
                }
                let reading = &mut this.indexing.documents;
                (reading.running, reading.progress) = (false, None);
                match done {
                    Ok((done, left)) => {
                        // Another program may have read any of them.
                        let changed = !matches!(done, CaughtUp::Whole { changed: false });
                        if done == CaughtUp::Elsewhere {
                            reading.retry = Some(cx.spawn(async move |this, cx| {
                                cx.background_executor().timer(ELSEWHERE).await;
                                this.update(cx, |this, cx| this.read_documents(cx)).ok();
                            }));
                        }
                        if changed || left != reading.left {
                            reading.state += 1;
                        }
                        cx.notify();
                        (reading.left, reading.trouble) = (left, None);
                    }
                    Err(e) => {
                        reading.trouble = Some(e.why());
                        cx.notify();
                    }
                }
                if this.indexing.documents.again {
                    this.read_documents(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn reads_for(&self, index: &Arc<VaultIndex>) -> bool {
        self.indexing.index.as_ref().is_some_and(|open| Arc::ptr_eq(open, index))
    }

    /// The panel says how far the reading is, and finds what was read so far.
    fn follow_reading(&self, index: Arc<VaultIndex>, told: Arc<[AtomicUsize; 2]>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for tick in 1.. {
                cx.background_executor().timer(TICK).await;
                let going = this.update(cx, |this, cx| {
                    let going = this.reads_for(&index) && this.indexing.documents.running;
                    let now = (told[0].load(Ordering::Relaxed), told[1].load(Ordering::Relaxed));
                    if going && now.1 > 0 {
                        let reading = &mut this.indexing.documents;
                        if reading.progress.replace(now) != Some(now) {
                            cx.notify();
                        }
                        if tick % TICKS == 0 {
                            reading.state += 1;
                            cx.notify();
                        }
                    }
                    going
                });
                if !going.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Searches the documents in the background, if the search or what was read of them changed.
    pub(super) fn search_documents(&mut self, query: &str, options: FindOptions, cx: &mut Context<Self>) {
        let (state, habits) = (self.indexing.documents.state, self.habits.clone());
        // None yet: the search is done once it is open.
        let (Some(index), Some(find)) = (self.indexing.index.clone(), &mut self.vault_find) else { return };
        let asked = Some((query.to_string(), options));
        let same = find.documents.asked == asked;
        // While more of them are read, a search under way goes to its end: the next one sees the rest.
        if same && (find.documents.seen == state || find.documents.busy.is_some()) {
            return;
        }
        find.documents.stop.store(true, Ordering::Relaxed);
        let failed = same && find.documents.trouble.is_some();
        let stop = Arc::new(AtomicBool::new(false));
        find.documents = DocumentFind {
            asked: asked.clone(),
            seen: state,
            stop: stop.clone(),
            shown: find.documents.shown.take(),
            busy: None,
            trouble: None,
        };
        let Some(wanted) = Wanted::new(query, options) else {
            find.documents.shown = asked;
            return find.list_documents(Vec::new());
        };
        let habits = (*habits).clone();
        let work = cx.background_executor().spawn(async move {
            let root = index.vault().root().to_path_buf();
            let found = find_in_documents(&index, &wanted, &|path| kept(&habits, path), &stop)?;
            Ok::<_, StoreError>(found.into_iter().map(|found| group(&root, found)).collect::<Vec<_>>())
        });
        find.documents.busy = Some(cx.spawn(async move |this, cx| {
            let found = work.await;
            this.update(cx, |this, cx| {
                // The database was damaged, and is made again: the documents are read again. Once: a search that
                // still fails would go round for ever.
                if found.is_err() && !failed {
                    this.read_documents(cx);
                }
                if let Some(find) = &mut this.vault_find {
                    find.documents.trouble = found.as_ref().err().map(StoreError::why);
                    (find.documents.shown, find.documents.busy) = (asked, None);
                    find.list_documents(found.unwrap_or_default());
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

/// A document as the panel lists it: its passages are lines, and their number is their page.
fn group(root: &Path, found: FoundDocument) -> Group {
    let mut lines = String::new();
    let mut hits = Vec::new();
    for passage in found.passages {
        let start = lines.len();
        let moved = |at: Range<usize>| at.start + start..at.end + start;
        hits.push(logic::search::Hit {
            line: passage.page.unwrap_or(0),
            span: start..start + passage.text.len(),
            at: moved(passage.at),
        });
        lines.push_str(&passage.text);
    }
    Group::of_document(root.join(found.path.as_str()), found.path.name().to_string(), lines, hits)
}
