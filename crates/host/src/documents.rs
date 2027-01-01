//! The text of the vault's documents (PDF, books, slides): read once, in the background, and searched.

use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicBool, Ordering},
};

use library::{
    formats::{DocumentFormat, MAX_DOCUMENT_TEXT, document_format, read_pages},
    roundtrip::sha256,
};
use logic::{
    documents::{Page, Passage, Wanted, clean},
    path::VaultPath,
};
use pdf::PdfError;
use store::{
    Index, StoreError,
    index::{
        FileRow,
        documents::{Content, Documents, Reading},
    },
};

use crate::VaultIndex;

/// A larger file is not read: it is held whole in memory.
pub const MAX_DOCUMENT_BYTES: u64 = 512 * 1024 * 1024;
/// Pages read at a time, then kept: whoever else needs PDFium waits for these only, and a reading cut short goes on
/// from there.
const PART: usize = 50;
/// Readings of the same part that start and never end, the program gone each time, before the file is left alone.
// ponytail: an app quit during a part counts as a crash. A part takes a second or so; more tries if that is not enough.
const TRIES: usize = 5;
/// Passages given of one document, and of all.
pub const MOST_IN_ONE: usize = 200;
const MOST: usize = 5_000;

/// A document where the search was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundDocument {
    pub path: VaultPath,
    /// In the order of the text, `MOST_IN_ONE` at most.
    pub passages: Vec<Passage>,
}

/// What a comparison of the vault with what was read came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaughtUp {
    /// All that can be read is. `changed`: a search may find something else than before.
    Whole { changed: bool },
    /// `going` said to stop.
    Stopped,
    /// Another program of this computer is doing it.
    Elsewhere,
}

/// The documents a search does not see.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unsearched {
    /// Still to be read.
    pub waiting: usize,
    /// PDFs are among them, and PDFium, which reads them, is not in this installation.
    pub no_pdfium: bool,
    /// Pictures of pages: there is no text in them.
    pub no_text: Vec<VaultPath>,
    /// They ask for a password.
    pub locked: Vec<VaultPath>,
    pub damaged: Vec<VaultPath>,
    /// Over `MAX_DOCUMENT_BYTES`.
    pub too_large: Vec<VaultPath>,
}

impl Unsearched {
    /// Those that will stay so.
    pub fn refused(&self) -> usize {
        self.no_text.len() + self.locked.len() + self.damaged.len() + self.too_large.len()
    }
}

/// The documents the index knows.
fn documents_of(index: &VaultIndex) -> Vec<(FileRow, DocumentFormat)> {
    let format = |file: FileRow| {
        let format = document_format(file.path.name().rsplit_once('.')?.1)?;
        Some((file, format))
    };
    index.read(Index::files).into_iter().filter_map(format).collect()
}

fn no_pdfium() -> bool {
    matches!(pdf::info(b""), Err(PdfError::NoLibrary(_)))
}

/// Reads the documents that are new or changed, and forgets those that left. `going` is told how many are read, of
/// how many, and says whether to go on. It takes minutes the first time in a large library.
pub fn catch_up_documents(
    index: &VaultIndex,
    going: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<CaughtUp, StoreError> {
    let place = index.read(|index| index.file().to_path_buf());
    let mut files = documents_of(index);
    // No document, no database.
    let store = if files.is_empty() { Documents::existing(&place)? } else { Some(Documents::open(&place)?) };
    let Some(mut store) = store else { return Ok(CaughtUp::Whole { changed: false }) };
    let Some(_alone) = store.alone() else { return Ok(CaughtUp::Elsewhere) };
    // PDFium is missing: no PDF is to blame, and it may be there at the next launch.
    let no_pdfium = files.iter().any(|(_, format)| *format == DocumentFormat::Pdf) && no_pdfium();
    // Damaged, it is made again when it is asked.
    let known = store.known().or_else(|_| store.known())?;
    files.retain(|(file, _)| file.size <= MAX_DOCUMENT_BYTES);
    let there: HashSet<&VaultPath> = files.iter().map(|(file, _)| &file.path).collect();
    let gone: Vec<VaultPath> = known.keys().filter(|path| !there.contains(path)).cloned().collect();
    store.forget(&gone)?;
    let under: HashSet<VaultPath> = store
        .files()?
        .into_iter()
        .filter_map(|(path, content)| (content.reading == Reading::Under).then_some(path))
        .collect();
    files.retain(|(file, format)| {
        let same = known.get(&file.path) == Some(&(file.size, file.mtime_ns));
        (!same || under.contains(&file.path)) && !(no_pdfium && *format == DocumentFormat::Pdf)
    });
    // The most recent first: they are the ones looked for.
    files.sort_by_key(|(file, _)| std::cmp::Reverse(file.mtime_ns));
    let total = files.len();
    for (at, (file, format)) in files.into_iter().enumerate() {
        if !going(at, total) {
            return Ok(CaughtUp::Stopped);
        }
        // Gone or refused since it was listed: the next comparison sees it.
        let Ok(bytes) = index.vault().read(&file.path) else { continue };
        // The same bytes under another extension are read in another way.
        let content = store.place(&file, &format!("{format:?} {}", sha256(&bytes)))?;
        if content.reading == Reading::Under && !read(&mut store, content, format, &bytes, &mut || going(at, total))? {
            return Ok(CaughtUp::Stopped);
        }
    }
    // Every file has its content by now, those that moved too. Without PDFium, the PDFs that moved do not.
    if !no_pdfium {
        store.sweep()?;
    }
    going(total, total);
    Ok(CaughtUp::Whole { changed: total > 0 || !gone.is_empty() })
}

/// Reads a content from where it was left. Says whether it came to its end.
fn read(
    store: &mut Documents,
    content: Content,
    format: DocumentFormat,
    bytes: &[u8],
    going: &mut dyn FnMut() -> bool,
) -> Result<bool, StoreError> {
    let id = content.id;
    if content.tries >= TRIES {
        store.finish(id, Reading::Damaged)?;
        return Ok(true);
    }
    if format != DocumentFormat::Pdf {
        store.begin(id)?;
        let end = match read_pages(format, bytes) {
            Ok(pages) => {
                for part in pages.get(content.done..).unwrap_or_default().chunks(PART) {
                    store.add(id, part)?;
                    if !going() {
                        return Ok(false);
                    }
                }
                Reading::Read
            }
            Err(_) => Reading::Damaged,
        };
        store.finish(id, end)?;
        return Ok(true);
    }
    let (mut done, mut length) = (content.done, 0);
    let end = loop {
        store.begin(id)?;
        let part = match pdf::pages_text(bytes, done, PART) {
            Ok(part) => part,
            Err(PdfError::Encrypted) => break Reading::Locked,
            Err(_) => break Reading::Damaged,
        };
        let page = |(at, text): (usize, String)| Page { number: Some(done + at + 1), text: clean(&text) };
        let pages: Vec<Page> = part.pages.into_iter().enumerate().map(page).collect();
        store.add(id, &pages)?;
        done += pages.len();
        length += pages.iter().map(|page| page.text.len()).sum::<usize>();
        if pages.is_empty() || done >= part.page_count || length > MAX_DOCUMENT_TEXT {
            break Reading::Read;
        }
        if !going() {
            return Ok(false);
        }
    };
    store.finish(id, end)?;
    Ok(true)
}

/// The documents where `wanted` is, by name, those `keep` says to look in. `stop` ends it, with what it has.
pub fn find_in_documents(
    index: &VaultIndex,
    wanted: &Wanted,
    keep: &dyn Fn(&VaultPath) -> bool,
    stop: &AtomicBool,
) -> Result<Vec<FoundDocument>, StoreError> {
    let place = index.read(|index| index.file().to_path_buf());
    let Some(mut store) = Documents::existing(&place)? else { return Ok(Vec::new()) };
    let pages = store.pages_with(wanted.grams())?;
    let mut files = store.files()?;
    files.retain(|(path, content)| pages.contains_key(&content.id) && keep(path));
    files.sort_by_cached_key(|(path, _)| (path.name().to_lowercase(), path.clone()));
    let (mut out, mut total) = (Vec::new(), 0);
    for (path, content) in files {
        let mut passages = Vec::new();
        // What the last place took of the page that follows it.
        let (mut after, mut taken) = (0, 0);
        for &at in &pages[&content.id] {
            if stop.load(Ordering::Relaxed) || passages.len() >= MOST_IN_ONE || total + passages.len() >= MOST {
                break;
            }
            let Some((page, next)) = store.page(content.id, at)? else { continue };
            let (found, over) = wanted.find(&page, &next, if at == after { taken } else { 0 });
            (after, taken) = (at + 1, over);
            passages.extend(found);
        }
        passages.truncate(MOST_IN_ONE);
        total += passages.len();
        if !passages.is_empty() {
            out.push(FoundDocument { path, passages });
        }
    }
    Ok(out)
}

/// What a search leaves out, those `keep` says to look in.
pub fn unsearched(index: &VaultIndex, keep: &dyn Fn(&VaultPath) -> bool) -> Result<Unsearched, StoreError> {
    let mut out = Unsearched::default();
    let files = documents_of(index);
    if files.is_empty() {
        return Ok(out);
    }
    let place = index.read(|index| index.file().to_path_buf());
    let read = Documents::existing(&place)?.map(|mut store| store.files()).transpose()?.unwrap_or_default();
    let read: HashMap<VaultPath, Reading> = read.into_iter().map(|(path, content)| (path, content.reading)).collect();
    let mut pdfs_wait = false;
    for (file, format) in files.into_iter().filter(|(file, _)| keep(&file.path)) {
        match read.get(&file.path) {
            _ if file.size > MAX_DOCUMENT_BYTES => out.too_large.push(file.path),
            None | Some(Reading::Under) => {
                out.waiting += 1;
                pdfs_wait |= format == DocumentFormat::Pdf;
            }
            Some(Reading::Read) => {}
            Some(Reading::NoText) => out.no_text.push(file.path),
            Some(Reading::Locked) => out.locked.push(file.path),
            Some(Reading::Damaged) => out.damaged.push(file.path),
        }
    }
    out.no_pdfium = pdfs_wait && no_pdfium();
    Ok(out)
}
