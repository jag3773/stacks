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
    file: PathBuf,
    db: Connection,
    names: RefCell<Option<(i64, Arc<names::Names>)>>,
    broken: Cell<bool>,
    renewed: usize,
    report: WalkReport,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum State {
    Readable,
    NotUtf8,
    TooLarge,
    Denied,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NoteRow {
    pub path: VaultPath,
    pub disk_name: String,
    pub title: String,
    pub size: u64,
    pub mtime_ns: i64,
    pub tags: Vec<String>,
    pub aliases: Vec<String>,
    pub state: State,
    pub words: usize,
    pub template: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
    pub path: VaultPath,
    pub disk_name: String,
    pub size: u64,
    pub mtime_ns: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkRow {
    pub from: VaultPath,
    pub to: Option<VaultPath>,
    pub target: String,
    pub anchor: Option<String>,
    pub embed: bool,
    pub line: usize,
    pub text: String,
}

impl Index {
    pub fn open(vault: &Vault, cache_dir: &Path) -> Result<Index, StoreError> {
        let mut index = Index::attach(vault, cache_dir)?;
        if !index.is_built()? {
            index.refresh()?;
        }
        Ok(index)
    }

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

    pub fn is_built(&self) -> Result<bool, StoreError> {
        Ok(schema::is_built(&self.db)?)
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn report(&self) -> &WalkReport {
        &self.report
    }

    pub fn is_damaged(&self) -> bool {
        self.broken.get()
    }

    pub fn set_damaged(&self) {
        self.broken.set(true);
    }

    pub fn renewed(&self) -> usize {
        self.renewed
    }

    fn answer<T: Default>(&self, found: rusqlite::Result<T>) -> T {
        found.unwrap_or_else(|e| {
            self.broken.set(self.broken.get() || schema::is_corrupt(&e));
            T::default()
        })
    }
}
