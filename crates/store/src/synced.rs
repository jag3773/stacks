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

pub type Sum = [u8; 32];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sight {
    pub size: u64,
    pub mtime_ns: i64,
    pub inode: u64,
    pub changed_ns: i64,
}

impl Sight {
    fn of(meta: &fs::Metadata) -> Sight {
        #[cfg(unix)]
        let changed_ns = {
            use std::os::unix::fs::MetadataExt;
            meta.ctime().saturating_mul(1_000_000_000).saturating_add(meta.ctime_nsec())
        };
        #[cfg(not(unix))]
        let changed_ns = 0;
        let Stamp { size, mtime_ns, inode } = Stamp::of(meta);
        Sight { size, mtime_ns, inode, changed_ns }
    }

    fn stamp(&self) -> Stamp {
        Stamp { size: self.size, mtime_ns: self.mtime_ns, inode: self.inode }
    }
}

enum Spot {
    Absent,
    Folder,
    File(PathBuf, fs::Metadata),
    Link(fs::Metadata),
    Other(fs::Metadata),
}

impl Vault {
    pub fn for_sync(root: &Path, rules: Rules) -> Result<Vault> {
        Vault::with_policy(root, ScanPolicy::for_sync(rules))
    }

    pub fn identity(&self) -> Option<(u64, u64)> {
        let meta = fs::metadata(&self.root).ok().filter(fs::Metadata::is_dir)?;
        Some((device(&meta), Stamp::of(&meta).inode))
    }

    pub fn is_disk(&self, folder: &VaultPath) -> bool {
        let at = self.absolute(folder);
        let at = if folder.is_root() { fs::canonicalize(&at).unwrap_or(at) } else { at };
        let on = |at: &Path| at.symlink_metadata().ok().filter(fs::Metadata::is_dir).map(|meta| device(&meta));
        on(&at).is_some_and(|disk| at.parent().and_then(on) != Some(disk))
    }

    pub fn look(&self, p: &VaultPath) -> Result<Option<Sight>> {
        Ok(match self.spot(p)? {
            Spot::Absent | Spot::Folder => None,
            Spot::File(_, meta) | Spot::Link(meta) | Spot::Other(meta) => Some(Sight::of(&meta)),
        })
    }

    fn sight_of(&self, p: &VaultPath, stamp: Stamp) -> Sight {
        let Stamp { size, mtime_ns, inode } = stamp;
        let now = self.look(p).ok().flatten().filter(|now| now.stamp() == stamp);
        now.unwrap_or(Sight { size, mtime_ns, inode, changed_ns: 0 })
    }

    pub fn open_file(&self, p: &VaultPath) -> Result<fs::File> {
        open_plain(&self.file(p)?).map_err(|e| match e.kind() {
            io::ErrorKind::InvalidInput => StoreError::NotAFile(p.clone()),
            _ => StoreError::from_io(p, e),
        })
    }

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

struct Before(Option<Stamp>);

const DATES_MAY_BE_EQUAL_WITHIN: Duration = Duration::from_secs(3);

impl Before {
    fn of(at: &Path) -> Before {
        let meta = at.symlink_metadata().ok();
        let old =
            |date: SystemTime| SystemTime::now().duration_since(date).is_ok_and(|age| age > DATES_MAY_BE_EQUAL_WITHIN);
        Before(meta.filter(|meta| meta.modified().is_ok_and(old)).map(|meta| Stamp::of(&meta)))
    }

    fn is(&self, at: &Path) -> bool {
        self.0.is_some() && self.0 == at.symlink_metadata().ok().map(|meta| Stamp::of(&meta))
    }
}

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
