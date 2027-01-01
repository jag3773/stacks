//! The crate's only doors to the outside. A computer gives real ones in `crates/replica`; a phone will give its own;
//! tests give theirs, in memory (`testing`).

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

/// The vault's folder. Every change is atomic, and made only if the file is still the one expected: another program may
/// be writing at the same moment, and nothing it writes is lost.
pub trait Folder: Send + Sync {
    /// Every file the rules let through, hidden ones too, in any order. What the rules leave out whole is not entered.
    /// A file missing from the answer is not there, unless `Seen::blind` says that its folder could not be read.
    fn scan(&self, rules: &Rules) -> Result<Seen, FolderError>;
    /// The same for a few paths: a file by itself, everything under a folder, nothing for what is gone.
    fn look_at(&self, paths: &[VaultPath], rules: &Rules) -> Result<Seen, FolderError>;
    /// How the file looks now; `None` if it is not there under these very letters, even on a disk that takes `Note` and
    /// `note` for one name.
    fn look(&self, p: &VaultPath) -> Result<Option<Look>, FolderError>;
    /// Whether a new file could have this name: nothing has it, in any letters where that is refused.
    fn is_free(&self, p: &VaultPath) -> Result<bool, FolderError>;
    fn open(&self, p: &VaultPath) -> Result<Box<dyn Read + Send>, FolderError>;
    /// A new file to fill, out of sight until it is put in place. Dropped before that, it leaves nothing.
    fn stage(&self, p: &VaultPath) -> Result<Box<dyn Staged>, FolderError>;
    /// Moves a file that still holds `expect`. `Taken` if another has the new name, in any letters on a disk that ignores
    /// them, or a folder does; the letters of its own may change. Fine if the move was done already.
    fn rename(&self, from: &VaultPath, to: &VaultPath, expect: Hash) -> Result<Look, FolderError>;
    /// Moves a file that still holds `expect` to the trash, and removes the folders this leaves empty.
    fn trash(&self, p: &VaultPath, expect: Hash) -> Result<(), FolderError>;
    /// A git operation is under way in the folder: files may hold conflict markers.
    fn busy(&self) -> Option<Busy>;
}

/// What a look at the folder found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub files: Vec<(VaultPath, Look)>,
    /// Folders that could not be read: what they held is unknown, and not deleted.
    pub blind: Vec<VaultPath>,
    /// What cannot be synced (a link, a name no path may hold), for the user.
    pub skipped: Vec<String>,
}

/// What `Staged::place` expects to find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect {
    Absent,
    Holds(Hash),
}

/// A file being filled.
pub trait Staged: Write + Send {
    /// Puts it in place, dated `mtime` (milliseconds since 1970), if what is there is as expected: `Changed` or `Taken`
    /// otherwise.
    fn place(self: Box<Self>, expect: Expect, mtime: i64) -> Result<Look, FolderError>;
}

/// What a create-once write did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Created {
    New,
    /// An object had this name already, and keeps its content.
    Taken,
}

/// Where the objects are. An error leaves it unknown whether the write was done.
pub trait Bucket: Send + Sync {
    /// Writes an object if none has this name. Of two at once, one wins and the other is told.
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>>;
    /// The object, or `len` bytes of it from `at`; `None` if it is not there. `TooLarge` beyond `max` bytes.
    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>>;
    /// The first `max` names that start with `prefix`, in order.
    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>>;
    /// Fine if it was not there.
    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>>;
}

/// What a device remembers. It can be lost at any time.
pub trait State: Send {
    fn load(&mut self) -> Result<Saved, String>;
    /// Writes everything or nothing.
    fn save(&mut self, changes: &Changes) -> Result<(), String>;
}

/// Where the keys are kept.
pub trait KeyStore: Send + Sync {
    /// Writes everything or nothing, and only says so once it is safe on the disk.
    fn keep(&self, secrets: &Secrets) -> Result<(), String>;
}

pub trait Clock: Send + Sync {
    /// Milliseconds since 1970.
    fn now_ms(&self) -> i64;
    /// The day a moment falls on, in the user's own time zone: `2026-10-09`.
    fn day(&self, at_ms: i64) -> String;
    /// Waits before another try.
    fn sleep(&self, ms: u64) -> BoxFuture<'_, ()>;
}

/// Chance a cryptographer would accept: the operating system's.
pub trait Chance: Send + Sync {
    fn fill(&self, bytes: &mut [u8]) -> io::Result<()>;
}
