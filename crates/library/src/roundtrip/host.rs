//! What the round trip needs of the computer and of the app.

use futures::future::BoxFuture;
use logic::path::VaultPath;

use crate::traits::LibraryError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileStat {
    pub size: u64,
    /// Milliseconds since 1970.
    pub mtime_ms: u64,
}

/// The files outside the vault and the programs. Paths are the system's own, as text.
pub trait TabletHost: Send + Sync {
    fn join(&self, dir: &str, name: &str) -> String;
    fn read_file(&self, path: &str) -> Result<Vec<u8>, LibraryError>;
    /// Writes a file whole: beside it, then renamed, so that a sync never sends half of one. `replaces` is
    /// the file to replace, `None` when there is none. When the file there is another one by now, nothing is
    /// written and it says false.
    fn write_file(&self, path: &str, bytes: &[u8], replaces: Option<FileStat>) -> Result<bool, LibraryError>;
    /// `None` when there is no such file.
    fn stat(&self, path: &str) -> Option<FileStat>;
    fn is_directory(&self, path: &str) -> bool;
    /// The names of the files in a folder, not of those under it.
    fn list(&self, dir: &str) -> Result<Vec<String>, LibraryError>;
    /// A new private temporary folder.
    fn temp_dir(&self) -> Result<String, LibraryError>;
    fn remove_dir(&self, path: &str);
    /// Runs a command of the shell in the vault's folder: its exit code, `None` when it took too long, and
    /// all it printed.
    fn run<'a>(
        &'a self,
        command: &'a str,
        timeout_ms: u64,
    ) -> BoxFuture<'a, Result<(Option<i32>, String), LibraryError>>;
    /// A path quoted for the system's shell.
    fn quote(&self, path: &str) -> String;
    fn wait(&self, ms: u64) -> BoxFuture<'_, ()>;
}

/// One of the two copies of a PDF.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopyInfo {
    pub stat: FileStat,
    /// `None` when it cannot be read.
    pub annotations: Option<usize>,
}

/// Two copies that both changed, for the user to choose from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictInfo {
    pub note: VaultPath,
    pub attachment: VaultPath,
    pub vault: CopyInfo,
    pub tablet: CopyInfo,
}

/// Which copy stays the PDF of the note. The other is kept beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    Tablet,
    Vault,
    /// Nothing is done, and the question comes back at the next check.
    Later,
}

pub trait RoundTripUi: Send + Sync {
    fn notice(&self, message: &str);
    fn conflict(&self, info: ConflictInfo) -> BoxFuture<'_, ConflictChoice>;
}

/// Writes the annotations of a PDF in its note.
pub trait Extraction: Send + Sync {
    /// `pdf` is what the note's PDF holds. It gives what to tell the user.
    fn extract<'a>(&'a self, note: &'a VaultPath, pdf: &'a [u8]) -> BoxFuture<'a, Result<String, LibraryError>>;
}
