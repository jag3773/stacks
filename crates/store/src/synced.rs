//! The vault as sync sees it: hidden files too, no link followed, and each name as the disk spells it. Every change
//! names the SHA-256 it expects to find, because another program may be writing at the same moment.
//!
//! Only `Vault::for_sync` opens a vault that may write under `.obsidian`, as the user's rules decide there.

mod carry;
mod change;
mod receive;
mod scan;
mod spelling;
#[cfg(test)]
mod tests;

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use logic::{path::VaultPath, sync::filter::Rules};
use sha2::{Digest, Sha256};

use self::spelling::is_spelled;
pub use self::{receive::StagedFile, scan::Found};
use crate::{
    error::StoreError,
    files::Vault,
    fs::{open_plain, refuses_name},
    policy::ScanPolicy,
    stamp::Stamp,
    walk::device,
};

type Result<T> = std::result::Result<T, StoreError>;

/// The SHA-256 of a whole file.
pub type Sum = [u8; 32];

/// What is at a path, no link followed. Of the last three, the state of what stands there or in the way.
enum Spot {
    Absent,
    Folder,
    File(PathBuf, fs::Metadata),
    /// A link, or a path that goes through one.
    Link(fs::Metadata),
    /// A pipe or a device.
    Other(fs::Metadata),
}

impl Vault {
    /// The vault in the folder `root`, for sync: `rules` decide what is seen and watched, and hidden folders are folders
    /// like any other.
    pub fn for_sync(root: &Path, rules: Rules) -> Result<Vault> {
        Vault::with_policy(root, ScanPolicy::for_sync(rules))
    }

    /// The vault's folder itself: another one under the same name has another answer, as an empty one has where a disk
    /// was mounted. `None` if there is none.
    pub fn identity(&self) -> Option<(u64, u64)> {
        let meta = fs::metadata(&self.root).ok().filter(fs::Metadata::is_dir)?;
        Some((device(&meta), Stamp::of(&meta).inode))
    }

    /// The folder is there, on another disk than the folder it is in.
    pub fn is_disk(&self, folder: &VaultPath) -> bool {
        let at = self.absolute(folder);
        let at = if folder.is_root() { fs::canonicalize(&at).unwrap_or(at) } else { at };
        let on = |at: &Path| at.symlink_metadata().ok().filter(fs::Metadata::is_dir).map(|meta| device(&meta));
        on(&at).is_some_and(|disk| at.parent().and_then(on) != Some(disk))
    }

    /// How the file looks; `None` if there is none, or only a folder. What stands there and is no file, and the link the
    /// path goes through, look like themselves: nobody deleted what was there.
    pub fn look(&self, p: &VaultPath) -> Result<Option<Stamp>> {
        Ok(match self.spot(p)? {
            Spot::Absent | Spot::Folder => None,
            Spot::File(_, meta) | Spot::Link(meta) | Spot::Other(meta) => Some(Stamp::of(&meta)),
        })
    }

    /// The file, to read it by pieces.
    pub fn open_file(&self, p: &VaultPath) -> Result<fs::File> {
        open_plain(&self.file(p)?).map_err(|e| match e.kind() {
            io::ErrorKind::InvalidInput => StoreError::NotAFile(p.clone()),
            _ => StoreError::from_io(p, e),
        })
    }

    /// Where the plain file `p` is on the disk.
    fn file(&self, p: &VaultPath) -> Result<PathBuf> {
        match self.spot(p)? {
            Spot::File(disk, _) => Ok(disk),
            Spot::Absent | Spot::Folder => Err(StoreError::NotFound(p.clone())),
            Spot::Link(_) | Spot::Other(_) => Err(StoreError::NotAFile(p.clone())),
        }
    }

    fn spot(&self, p: &VaultPath) -> Result<Spot> {
        let mut spot = Spot::Folder;
        for (at, part) in self.steps(p) {
            // A file where the path has a folder.
            if !matches!(spot, Spot::Folder) {
                return Ok(Spot::Absent);
            }
            spot = step(&at, &part).map_err(|e| StoreError::from_io(p, e))?;
            if matches!(spot, Spot::Absent | Spot::Link(_)) {
                return Ok(spot);
            }
        }
        Ok(spot)
    }

    /// Each folder on the way to `p` and `p` itself: where it is on the disk, and its name in the vault.
    fn steps(&self, p: &VaultPath) -> Vec<(PathBuf, String)> {
        let disk = self.absolute(p);
        let names = disk.strip_prefix(&self.root).unwrap_or(Path::new("")).components();
        let mut at = self.root.clone();
        let mut steps = Vec::new();
        for (name, part) in names.zip(p.as_str().split('/')) {
            at.push(name);
            steps.push((at.clone(), part.to_string()));
        }
        steps
    }
}

/// What the disk has at `at`, which the vault calls `part`.
fn step(at: &Path, part: &str) -> io::Result<Spot> {
    use io::ErrorKind::{NotADirectory, NotFound};
    let meta = match at.symlink_metadata() {
        Err(e) if matches!(e.kind(), NotFound | NotADirectory) || refuses_name(&e) => return Ok(Spot::Absent),
        meta => meta?,
    };
    Ok(match meta.file_type() {
        _ if !is_spelled(at, part) => Spot::Absent,
        kind if kind.is_symlink() => Spot::Link(meta),
        kind if kind.is_dir() => Spot::Folder,
        kind if kind.is_file() => Spot::File(at.to_path_buf(), meta),
        _ => Spot::Other(meta),
    })
}

/// The state of a file before it was read whole: if it has it still, under the lock of its folder, it is not read again,
/// and a note saved there does not wait for a film.
struct Before(Option<Stamp>);

/// A disk may date two writes as one if they are this close.
const TICK: Duration = Duration::from_secs(3);

impl Before {
    fn of(at: &Path) -> Before {
        let meta = at.symlink_metadata().ok();
        let old = |date: SystemTime| SystemTime::now().duration_since(date).is_ok_and(|age| age > TICK);
        Before(meta.filter(|meta| meta.modified().is_ok_and(old)).map(|meta| Stamp::of(&meta)))
    }

    fn is(&self, at: &Path) -> bool {
        self.0.is_some() && self.0 == at.symlink_metadata().ok().map(|meta| Stamp::of(&meta))
    }
}

/// The file at `at` if it is a plain one that holds `sum`: its state from before it was read, so that a later write shows.
fn holding(at: &Path, sum: &Sum) -> io::Result<Option<Stamp>> {
    let mut file = match open_plain(at) {
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidInput) => return Ok(None),
        file => file?,
    };
    let stamp = Stamp::of(&file.metadata()?);
    let (mut now, mut piece) = (Sha256::new(), vec![0; 1 << 16]);
    loop {
        match file.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => now.update(&piece[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok((now.finalize().as_slice() == sum).then_some(stamp))
}
