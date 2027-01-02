mod read;
mod write;

use std::{
    collections::HashMap,
    fs,
    ops::Range,
    path::{Path, PathBuf},
};

use logic::{documents::Page, path::VaultPath};
use rusqlite::Connection;

use super::{FileRow, schema};
use crate::error::StoreError;

const TABLES: schema::Tables =
    schema::Tables { version: 3, made_by: include_str!("../../../migrations/documents.sql") };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reading {
    Under,
    Read,
    Partly,
    NoText,
    Locked,
    Damaged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    pub id: i64,
    pub reading: Reading,
    pub tries: usize,
    pub done: usize,
}

pub struct Documents {
    file: PathBuf,
    db: Connection,
}

#[derive(Default)]
pub struct Following {
    of: Option<(i64, Range<usize>)>,
    text: String,
}

pub struct Alone {
    _place: Option<fs::File>,
}

impl Documents {
    pub fn open(index: &Path) -> Result<Documents, StoreError> {
        let file = place(index);
        Ok(Documents { db: schema::open(&file, &TABLES)?, file })
    }

    pub fn existing(index: &Path) -> Result<Option<Documents>, StoreError> {
        place(index).exists().then(|| Documents::open(index)).transpose()
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn alone(&self) -> Option<Alone> {
        let Ok(place) = fs::File::options().create(true).append(true).open(self.file.with_extension("lock")) else {
            return Some(Alone { _place: None });
        };
        match place.try_lock() {
            Err(fs::TryLockError::WouldBlock) => None,
            Err(fs::TryLockError::Error(_)) => Some(Alone { _place: None }),
            Ok(()) => Some(Alone { _place: Some(place) }),
        }
    }

    pub fn known(&mut self) -> Result<HashMap<VaultPath, Option<(u64, i64)>>, StoreError> {
        let known = read::known(&self.db);
        self.answer(known)
    }

    pub fn files(&mut self) -> Result<Vec<(VaultPath, Content)>, StoreError> {
        let files = read::files(&self.db);
        self.answer(files)
    }

    pub fn pages_with(&mut self, grams: &[String]) -> Result<HashMap<i64, Vec<usize>>, StoreError> {
        let pages = read::pages_with(&self.db, grams);
        self.answer(pages)
    }

    pub fn page(
        &mut self,
        content: i64,
        ord: usize,
        following: &mut Following,
    ) -> Result<Option<(Page, String)>, StoreError> {
        let page = read::page(&self.db, content, ord, following);
        self.answer(page)
    }

    pub fn place(&mut self, file: &FileRow, hash: &str) -> Result<Content, StoreError> {
        let placed = write::place(&mut self.db, file, hash);
        self.answer(placed)
    }

    pub fn forget(&mut self, files: &[VaultPath]) -> Result<(), StoreError> {
        let forgotten = write::forget(&mut self.db, files);
        self.answer(forgotten)
    }

    pub fn set_stale(&mut self, files: &[VaultPath]) -> Result<(), StoreError> {
        let set = write::set_stale(&mut self.db, files);
        self.answer(set)
    }

    pub fn sweep(&mut self, spared: Option<&str>) -> Result<(), StoreError> {
        let swept = write::sweep(&mut self.db, spared);
        self.answer(swept)
    }

    pub fn begin(&mut self, content: i64) -> Result<(), StoreError> {
        let begun = write::begin(&self.db, content);
        self.answer(begun)
    }

    pub fn add(&mut self, content: i64, pages: &[Page]) -> Result<(), StoreError> {
        let added = write::add(&mut self.db, content, pages);
        self.answer(added)
    }

    pub fn finish(&mut self, content: i64, reading: Reading) -> Result<(), StoreError> {
        let finished = write::finish(&mut self.db, content, reading);
        self.answer(finished)
    }

    fn answer<T>(&mut self, done: rusqlite::Result<T>) -> Result<T, StoreError> {
        if let Err(e) = &done
            && schema::is_corrupt(e)
        {
            self.db = schema::renew(&self.file, &TABLES)?;
        }
        Ok(done?)
    }
}

fn place(index: &Path) -> PathBuf {
    index.with_file_name("documents.sqlite")
}

fn code(reading: Reading) -> i64 {
    match reading {
        Reading::Under => 0,
        Reading::Read => 1,
        Reading::NoText => 2,
        Reading::Locked => 3,
        Reading::Damaged => 4,
        Reading::Partly => 5,
    }
}

fn reading(code: i64) -> Reading {
    match code {
        0 => Reading::Under,
        1 => Reading::Read,
        2 => Reading::NoText,
        3 => Reading::Locked,
        5 => Reading::Partly,
        _ => Reading::Damaged,
    }
}
