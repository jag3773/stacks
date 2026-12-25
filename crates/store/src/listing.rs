//! What a folder of the vault holds: one level for the file tree, or every file below it.

use std::{fs, io, path::PathBuf};

use logic::path::VaultPath;

use crate::{
    error::StoreError,
    files::Vault,
    policy::{EntryInfo, Verdict},
    stamp::Stamp,
    walk::{WalkReport, children, device, walk_from},
};

type Result<T> = std::result::Result<T, StoreError>;

/// What a folder holds, for the file tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub path: VaultPath,
    /// Its name as the disk spells it.
    pub disk_name: String,
    pub folder: bool,
    pub size: u64,
    pub mtime_ns: i64,
    /// Its name starts with a dot, or it is in such a folder.
    pub hidden: bool,
    /// `Skip`: it can be opened, but the index does not know it.
    pub verdict: Verdict,
}

impl Vault {
    /// What `folder` holds, hidden and skipped entries included and said so, in the order of the names.
    pub fn list(&self, folder: &VaultPath) -> Result<Vec<Child>> {
        let dir = self.absolute(folder);
        let found = children(folder, &dir, &mut WalkReport::default()).map_err(|e| StoreError::from_io(folder, e))?;
        let disk_of_root = fs::metadata(&self.real).ok().map(|m| device(&m));
        let child = |(path, disk, kind): (VaultPath, PathBuf, fs::FileType)| {
            // A link that leads nowhere is still an entry.
            let meta = fs::metadata(&disk).or_else(|_| disk.symlink_metadata()).ok()?;
            let through_link = kind.is_symlink() || !folder.is_root();
            let info = EntryInfo {
                path: &path,
                folder: meta.is_dir(),
                size: meta.len(),
                outside_root: through_link && !fs::canonicalize(&disk).is_ok_and(|real| real.starts_with(&self.real)),
                other_device: disk_of_root.is_some_and(|d| d != device(&meta)),
            };
            let verdict = if meta.is_dir() || meta.is_file() { self.policy.judge(&info) } else { Verdict::Skip };
            Some(Child {
                disk_name: disk.file_name()?.to_str()?.to_string(),
                folder: meta.is_dir(),
                size: meta.len(),
                mtime_ns: Stamp::of(&meta).mtime_ns,
                hidden: path.is_hidden(),
                verdict,
                path,
            })
        };
        Ok(found.into_iter().filter_map(child).collect())
    }

    /// Every visible file under `folder`, however deep, in the order of their paths. A folder that does not
    /// exist is empty.
    pub fn files(&self, folder: &VaultPath) -> Result<Vec<VaultPath>> {
        let dir = self.absolute(folder);
        let mut found = Vec::new();
        let mut keep = |batch: Vec<crate::walk::Entry>| {
            found.extend(batch.into_iter().filter(|e| !e.folder).map(|e| e.path));
        };
        let report = walk_from(&self.root, folder, &dir, &self.policy, &mut keep);
        if let Some((_, kind)) = report.unreadable.iter().find(|(path, _)| path == folder)
            && *kind != io::ErrorKind::NotFound
        {
            return Err(StoreError::from_io(folder, (*kind).into()));
        }
        found.sort();
        Ok(found)
    }
}
