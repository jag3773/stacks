//! The index of a vault: names, links, tags, properties and words of its notes, in an SQLite file kept in
//! the system's cache folder. It is a copy: the files are the truth, and deleting it loses nothing.
//!
//! One connection belongs to one thread. The app keeps one that writes, on a background thread, and opens
//! another to read while it works: readers see the last finished batch and never wait.
//!
//! This module owns `index.sqlite` and its tables (AGENTS.md, rule 3); `scan` is their only writer.

pub mod documents;
mod dump;
mod facts;
mod library;
mod listing;
mod names;
mod parse;
mod pass;
mod read;
mod scan;
mod schema;
mod search;
mod write;

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    sync::Arc,
};

use logic::path::VaultPath;
use rusqlite::Connection;

use crate::{error::StoreError, files::Vault, walk::WalkReport};

pub use facts::{Asked, Facts};
pub use listing::{Listing, Version};
pub(crate) use names::{Names, is_relative, moved};
pub use scan::{Progress, RefreshStats};
pub use search::SearchHit;

pub struct Index {
    vault: Vault,
    /// The database file.
    file: PathBuf,
    db: Connection,
    /// The names links are resolved with, and the state of the database they were read in.
    names: RefCell<Option<(i64, Arc<names::Names>)>>,
    /// A reader met a damaged page: the next refresh starts from nothing.
    broken: Cell<bool>,
    /// How many times the database file was replaced by a new one.
    renewed: usize,
    report: WalkReport,
}

/// Whether the text of a note could be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Readable,
    /// Not text: it is shown as such, never as an empty note, and never written.
    NotUtf8,
    /// Larger than `ScanPolicy::max_indexed_bytes`: known by its name only.
    TooLarge,
    /// The system refuses it to this user, or the disk failed.
    Denied,
}

/// A note, without its text.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteRow {
    pub path: VaultPath,
    /// Its name as the disk spells it; `Vault::absolute` gives the whole path.
    pub disk_name: String,
    /// Its `# ` heading at the top, or its name.
    pub title: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub state: State,
    pub words: usize,
    /// In the templates folder: it has no tag, link, alias or property of its own.
    pub template: bool,
}

/// A file that is not a note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub path: VaultPath,
    pub disk_name: String,
    pub size: u64,
    pub mtime_ns: i64,
}

/// A link of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub from: VaultPath,
    /// What it reaches; `None` when no file answers it.
    pub to: Option<VaultPath>,
    /// The name it is written with, without anchor nor alias.
    pub target: String,
    /// The heading or `^block` after `#`.
    pub anchor: Option<String>,
    pub embed: bool,
    /// From 1.
    pub line: usize,
    /// The text of that line, cut around the link when it is long.
    pub text: String,
}

impl Index {
    /// The index of `vault` in `cache_dir`, built if it was never built, damaged or of an older version of
    /// the app. What changed since is only read by `refresh`.
    pub fn open(vault: &Vault, cache_dir: &Path) -> Result<Index, StoreError> {
        let mut index = Index::attach(vault, cache_dir)?;
        if !index.is_built()? {
            index.refresh()?;
        }
        Ok(index)
    }

    /// `open` without reading the vault: the index may be empty. To show progress, attach then
    /// `refresh_with`.
    pub fn attach(vault: &Vault, cache_dir: &Path) -> Result<Index, StoreError> {
        let file = schema::place(vault, cache_dir)?;
        let db = schema::open(&file, &schema::INDEX)?;
        Ok(Index {
            vault: vault.clone(),
            file,
            db,
            names: RefCell::default(),
            broken: Cell::new(false),
            renewed: 0,
            report: WalkReport::default(),
        })
    }

    /// The whole vault was read once.
    pub fn is_built(&self) -> Result<bool, StoreError> {
        Ok(schema::is_built(&self.db)?)
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// The database file. Deleting its folder deletes the index.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// What the last `refresh` or `rebuild` of this index could not take in: folders that refuse to be
    /// listed, names that cannot be a path of the vault.
    pub fn report(&self) -> &WalkReport {
        &self.report
    }

    /// An answer met a damaged page, and may lack something. The next `refresh` makes a new database.
    pub fn is_damaged(&self) -> bool {
        self.broken.get()
    }

    /// Another connection to this database met a damaged page.
    pub fn set_damaged(&self) {
        self.broken.set(true);
    }

    /// How many times this connection replaced the database: the others still read the old file, and must be
    /// opened again (`attach`).
    pub fn renewed(&self) -> usize {
        self.renewed
    }

    /// The answer of a reader. A damaged database gives an empty one, and the next refresh rebuilds it.
    fn answer<T: Default>(&self, found: rusqlite::Result<T>) -> T {
        found.unwrap_or_else(|e| {
            self.broken.set(self.broken.get() || schema::is_corrupt(&e));
            T::default()
        })
    }
}
