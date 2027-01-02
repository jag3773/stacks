use std::io::{self, Read, Write};

use futures::future::BoxFuture;
use logic::{
    path::VaultPath,
    sync::{filter::Rules, git_state::Busy},
};

use crate::{
    error::{BucketError, FolderError},
    model::{Changes, Hash, Look, Saved, Secrets},
};

pub trait Folder: Send + Sync {
    fn scan(&self, rules: &Rules) -> Result<Seen, FolderError>;
    fn look_at(&self, paths: &[VaultPath], rules: &Rules) -> Result<Seen, FolderError>;
    fn look(&self, p: &VaultPath) -> Result<Option<Look>, FolderError>;
    fn is_free(&self, p: &VaultPath) -> Result<bool, FolderError>;
    fn open(&self, p: &VaultPath) -> Result<Box<dyn Read + Send>, FolderError>;
    fn stage(&self, p: &VaultPath) -> Result<Box<dyn Staged>, FolderError>;
    fn rename(&self, from: &VaultPath, to: &VaultPath, expect: Hash) -> Result<Look, FolderError>;
    fn trash(&self, p: &VaultPath, expect: Hash) -> Result<(), FolderError>;
    fn busy(&self) -> Option<Busy>;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub files: Vec<(VaultPath, Look)>,
    pub blind: Vec<VaultPath>,
    pub unread: Vec<VaultPath>,
    pub skipped: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    Absent,
    Holds(Hash),
}

pub trait Staged: Write + Send {
    fn place(self: Box<Self>, expect: Expect, mtime: i64) -> Result<Look, FolderError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Created {
    New,
    Taken,
}

pub trait Bucket: Send + Sync {
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>>;
    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>>;
    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>>;
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>>;
}

pub trait State: Send {
    fn load(&mut self) -> Result<Saved, String>;
    fn save(&mut self, changes: &Changes) -> Result<(), String>;
}

pub trait KeyStore: Send + Sync {
    fn keep(&self, secrets: &Secrets) -> Result<(), String>;
}

pub trait Clock: Send + Sync {
    fn now_ms(&self) -> i64;
    fn day(&self, at_ms: i64) -> String;
    fn sleep(&self, ms: u64) -> BoxFuture<'_, ()>;
}

pub trait Chance: Send + Sync {
    fn fill(&self, bytes: &mut [u8]) -> io::Result<()>;
}
