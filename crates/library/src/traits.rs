use std::fmt;

use futures::future::BoxFuture;
use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::{PathError, VaultPath},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryError {
    NameTaken(VaultPath),
    NotFound(VaultPath),
    Changed(VaultPath),
    Cancelled,
    Invalid(String),
    Io(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::NameTaken(p) => write!(f, "{p} {}", tr("already exists", "existe déjà")),
            LibraryError::NotFound(p) => write!(f, "{p} {}", tr("does not exist", "n'existe pas")),
            LibraryError::Changed(p) => write!(f, "{p} {}", tr("changed on disk", "a changé sur le disque")),
            LibraryError::Cancelled => f.write_str(tr("the work was cancelled", "le travail a été interrompu")),
            LibraryError::Invalid(why) | LibraryError::Io(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<PathError> for LibraryError {
    fn from(e: PathError) -> Self {
        LibraryError::Invalid(e.to_string())
    }
}

pub trait VaultAccess: Send + Sync {
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError>;
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError>;
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError>;
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>;
    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError>;
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>;
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError>;
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError>;
    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError>;
    fn trash_as_read(&self, p: &VaultPath, was: &[u8]) -> Result<(), LibraryError> {
        if self.read_bytes(p)? == was { self.trash(p) } else { Err(LibraryError::Changed(p.clone())) }
    }
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError>;
    fn exists(&self, p: &VaultPath) -> bool;
    fn modified_ms(&self, p: &VaultPath) -> Option<u64>;
    fn properties(&self, p: &VaultPath) -> Result<Vec<(String, PropertyValue)>, LibraryError> {
        Ok(front::properties(&self.read(p)?))
    }
}

pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub timeout_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    pub content_type: Option<String>,
    pub headers: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    Offline(String),
    Timeout,
    Other(String),
}

impl fmt::Display for HttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HttpError::Timeout => f.write_str(tr("no answer in time", "pas de réponse à temps")),
            HttpError::Offline(why) | HttpError::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for HttpError {}

pub trait Http: Send + Sync {
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub trait Clock: Send + Sync {
    fn today(&self) -> Date;
    fn now_ms(&self) -> u64;
}
