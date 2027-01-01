//! The text of the documents of a vault (PDF, books, slides), to search in: an SQLite file beside the index, a copy
//! that can be thrown away as well.
//!
//! This module owns `documents.sqlite` (AGENTS.md, rule 3); `write` is its only writer. It does not read documents:
//! `host` does, and says what it found.

mod read;
mod write;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

use logic::{documents::Page, path::VaultPath};
use rusqlite::Connection;

use super::{FileRow, schema};
use crate::error::StoreError;

const TABLES: schema::Tables =
    schema::Tables { version: 2, made_by: include_str!("../../../migrations/documents.sql") };

/// How far the reading of a content is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reading {
    /// Not read, or not to its end.
    Under,
    Read,
    /// Read, and there is no text in it: a scan.
    NoText,
    /// It asks for a password.
    Locked,
    /// It is not what its name says, or the program crashed each time it read it. What was read before that is kept.
    Damaged,
}

/// What files hold: known by its hash, so a file that moves keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Content {
    pub id: i64,
    pub reading: Reading,
    /// Readings that started and did not end.
    pub tries: usize,
    /// The pages read so far.
    pub done: usize,
}

pub struct Documents {
    file: PathBuf,
    db: Connection,
}

/// While it is kept, no other process reads documents for this vault.
pub struct Alone {
    _place: Option<fs::File>,
}

impl Documents {
    /// The database that goes with an index (`Index::file`), made if there is none.
    pub fn open(index: &Path) -> Result<Documents, StoreError> {
        let file = place(index);
        Ok(Documents { db: schema::open(&file, &TABLES)?, file })
    }

    /// `open`, or `None` where no document was ever read.
    pub fn existing(index: &Path) -> Result<Option<Documents>, StoreError> {
        place(index).exists().then(|| Documents::open(index)).transpose()
    }

    /// The database file.
    pub fn file(&self) -> &Path {
        &self.file
    }

    /// The place of the one process that reads, or `None` while another has it. The system gives it back if the process
    /// dies. Where it cannot be locked, one works without it: what is written is the same.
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

    /// The files known, and the size and date they had.
    pub fn known(&mut self) -> Result<HashMap<VaultPath, (u64, i64)>, StoreError> {
        let known = read::known(&self.db);
        self.answer(known)
    }

    /// The files and the content of each, by name.
    pub fn files(&mut self) -> Result<Vec<(VaultPath, Content)>, StoreError> {
        let files = read::files(&self.db);
        self.answer(files)
    }

    /// The pages that have all these groups of three letters, by content: every page when there are none. By their
    /// place in the content, in order.
    pub fn pages_with(&mut self, grams: &[String]) -> Result<HashMap<i64, Vec<usize>>, StoreError> {
        let pages = read::pages_with(&self.db, grams);
        self.answer(pages)
    }

    /// A page by its place, and the start of those that follow. `None` when it was taken away since.
    pub fn page(&mut self, content: i64, ord: usize) -> Result<Option<(Page, String)>, StoreError> {
        let page = read::page(&self.db, content, ord);
        self.answer(page)
    }

    /// The file holds the content of this hash: as it is known, or to be read. What it held before waits for `sweep`.
    pub fn place(&mut self, file: &FileRow, hash: &str) -> Result<Content, StoreError> {
        let placed = write::place(&mut self.db, file, hash);
        self.answer(placed)
    }

    /// These files are no longer documents of the vault. What they held waits for `sweep`: it may have another name now.
    pub fn forget(&mut self, files: &[VaultPath]) -> Result<(), StoreError> {
        let forgotten = write::forget(&mut self.db, files);
        self.answer(forgotten)
    }

    /// Removes the contents that no file holds, but those whose hash starts with `spared`.
    pub fn sweep(&mut self, spared: Option<&str>) -> Result<(), StoreError> {
        let swept = write::sweep(&mut self.db, spared);
        self.answer(swept)
    }

    /// A reading of this content starts: `add` or `finish` say that it did not crash.
    pub fn begin(&mut self, content: i64) -> Result<(), StoreError> {
        let begun = write::begin(&self.db, content);
        self.answer(begun)
    }

    /// The pages that follow those read so far.
    pub fn add(&mut self, content: i64, pages: &[Page]) -> Result<(), StoreError> {
        let added = write::add(&mut self.db, content, pages);
        self.answer(added)
    }

    /// The reading ended, and how: `Read` becomes `NoText` if no page has any.
    pub fn finish(&mut self, content: i64, reading: Reading) -> Result<(), StoreError> {
        let finished = write::finish(&mut self.db, content, reading);
        self.answer(finished)
    }

    /// What came of a question or a write. A damaged database is made again, empty: the next comparison with the vault
    /// fills it.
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
    }
}

fn reading(code: i64) -> Reading {
    match code {
        0 => Reading::Under,
        1 => Reading::Read,
        2 => Reading::NoText,
        3 => Reading::Locked,
        _ => Reading::Damaged,
    }
}
