use futures::future::BoxFuture;
use logic::path::VaultPath;

use crate::traits::LibraryError;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileStat {
    pub size: u64,
    pub mtime_ms: u64,
}

pub trait TabletHost: Send + Sync {
    fn join(&self, dir: &str, name: &str) -> String;
    fn read_file(&self, path: &str) -> Result<Vec<u8>, LibraryError>;
    fn write_file(&self, path: &str, bytes: &[u8], replaces: Option<FileStat>) -> Result<bool, LibraryError>;
    fn stat(&self, path: &str) -> Option<FileStat>;
    fn is_directory(&self, path: &str) -> bool;
    fn list(&self, dir: &str) -> Result<Vec<String>, LibraryError>;
    fn temp_dir(&self) -> Result<String, LibraryError>;
    fn remove_dir(&self, path: &str);
    fn run<'a>(
        &'a self,
        command: &'a str,
        timeout_ms: u64,
    ) -> BoxFuture<'a, Result<(Option<i32>, String), LibraryError>>;
    fn quote(&self, path: &str) -> String;
    fn wait(&self, ms: u64) -> BoxFuture<'_, ()>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopyInfo {
    pub stat: FileStat,
    pub annotations: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictInfo {
    pub note: VaultPath,
    pub attachment: VaultPath,
    pub vault: CopyInfo,
    pub tablet: CopyInfo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictChoice {
    Tablet,
    Vault,
    Later,
}

pub trait RoundTripUi: Send + Sync {
    fn notice(&self, message: &str);
    fn conflict(&self, info: ConflictInfo) -> BoxFuture<'_, ConflictChoice>;
}

pub trait Extraction: Send + Sync {
    fn extract<'a>(
        &'a self,
        note: &'a VaultPath,
        pdf: &'a VaultPath,
        bytes: &'a [u8],
    ) -> BoxFuture<'a, Result<String, LibraryError>>;
}
