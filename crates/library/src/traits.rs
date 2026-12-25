//! The library's only doors to the outside: the vault, the network, the clock and the computer. The
//! app gives real ones; tests give their own, in memory.

use std::fmt;

use futures::future::BoxFuture;
use logic::{
    front::{self, PropertyValue},
    lang::tr,
    path::{PathError, VaultPath},
};

/// Why an operation on the library did not happen. Nothing was overwritten in any of these cases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryError {
    /// A file already has this name, whatever its case or accent encoding.
    NameTaken(VaultPath),
    NotFound(VaultPath),
    /// The file changed on disk since it was read: nothing was written.
    Changed(VaultPath),
    /// The work was stopped before this step.
    Cancelled,
    /// What was given or found cannot be used; the text says why, for the user.
    Invalid(String),
    /// The disk refused.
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

/// The files of the vault. Every method is atomic: a kill leaves the old content or the new one.
pub trait VaultAccess: Send + Sync {
    /// The text of a note. A file that is not UTF-8 is `Invalid`, never an empty text.
    fn read(&self, p: &VaultPath) -> Result<String, LibraryError>;
    fn read_bytes(&self, p: &VaultPath) -> Result<Vec<u8>, LibraryError>;
    /// Replaces the text of a file, or creates it.
    fn write(&self, p: &VaultPath, text: &str) -> Result<(), LibraryError>;
    fn write_bytes(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>;
    /// Writes over a file only while it still holds `was`: otherwise `Changed`, or `NotFound` when it is gone,
    /// and nothing is written. The comparison comes last, as close to the write as the system allows.
    fn replace(&self, p: &VaultPath, was: &[u8], bytes: &[u8]) -> Result<(), LibraryError>;
    /// Creates a file, and its folders; `NameTaken` if one has this name.
    fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<(), LibraryError>;
    /// Moves a file, creating the folders it goes to. `NameTaken` if another file has the new name.
    /// Links to the file are not touched: see `rename_and_relink`.
    fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError>;
    /// `rename`, and every link of the vault that named the file names it again.
    fn rename_and_relink(&self, from: &VaultPath, to: &VaultPath) -> Result<(), LibraryError>;
    /// Moves a file to the vault's trash. Nothing is destroyed.
    fn trash(&self, p: &VaultPath) -> Result<(), LibraryError>;
    /// `trash`, only while the file holds `was`: otherwise `Changed`, and it stays. Where other programs write in
    /// the vault, nothing they write may fall between the comparison and the move.
    fn trash_as_read(&self, p: &VaultPath, was: &[u8]) -> Result<(), LibraryError> {
        if self.read_bytes(p)? == was { self.trash(p) } else { Err(LibraryError::Changed(p.clone())) }
    }
    /// Every file under `folder`, however deep, in path order. Hidden files and folders are left out,
    /// and a folder that does not exist is empty.
    fn list(&self, folder: &VaultPath) -> Result<Vec<VaultPath>, LibraryError>;
    fn exists(&self, p: &VaultPath) -> bool;
    /// When the file was last written, in milliseconds since 1970.
    fn modified_ms(&self, p: &VaultPath) -> Option<u64>;
    /// The properties of a note, in their order. The app answers from its index.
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
    /// Every header received, its name as sent.
    pub headers: Vec<(String, String)>,
}

/// Why no response came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    /// The computer is offline, or the host cannot be reached.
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
    /// Asks and waits, no longer than the request's timeout.
    fn send(&self, req: Request) -> BoxFuture<'_, Result<Response, HttpError>>;
}

/// A day of the calendar, in the user's own time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl fmt::Display for Date {
    /// `2026-01-31`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

pub trait Clock: Send + Sync {
    fn today(&self) -> Date;
    /// Milliseconds since 1970.
    fn now_ms(&self) -> u64;
}
