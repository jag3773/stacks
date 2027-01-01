//! The folder in memory, as the engine sees it.

use std::io::{self, Cursor, Read, Write};

use logic::{
    path::VaultPath,
    sync::{
        filter::{Rules, Verdict},
        git_state::Busy,
    },
};

use super::{Disk, File, MemoryFolder, first_parts, path};
use crate::{
    crypto::seal::sha256,
    doors::{Expect, Folder, Seen, Staged},
    error::FolderError,
    model::{Hash, Look},
    testing::power::CUT,
};

impl MemoryFolder {
    /// The folder can be asked about `p`.
    fn reach(&self, disk: &Disk, p: &VaultPath) -> Result<(), FolderError> {
        if !self.power.is_on() {
            return Err(FolderError::Io(p.clone(), CUT.to_string()));
        }
        if disk.gone {
            return Err(FolderError::Gone);
        }
        if disk.blind.iter().any(|folder| p.is_in(folder)) {
            return Err(FolderError::Io(p.clone(), "permission denied".to_string()));
        }
        Ok(())
    }

    /// One change: another program has its moment, then `step` looks and acts with nobody in between.
    fn mutate<T>(
        &self,
        p: &VaultPath,
        step: impl FnOnce(&mut Disk) -> Result<T, FolderError>,
    ) -> Result<T, FolderError> {
        self.reach(&self.disk(), p)?;
        let hook = {
            let mut disk = self.disk();
            disk.mutations += 1;
            let n = disk.mutations;
            disk.before_mutation.remove(&n)
        };
        if let Some(hook) = hook {
            hook(self);
        }
        let mut disk = self.disk();
        // Again: the hook may have cut the power or unplugged the disk.
        self.reach(&disk, p)?;
        let done = step(&mut disk)?;
        self.power.spend();
        Ok(done)
    }

    fn see(&self, paths: &[VaultPath], rules: &Rules) -> Result<Seen, FolderError> {
        let disk = self.disk();
        if !self.power.is_on() {
            return Err(FolderError::Io(VaultPath::root(), CUT.to_string()));
        }
        if disk.gone {
            return Err(FolderError::Gone);
        }
        let mut seen = Seen::default();
        for folder in disk.blind.iter().filter(|folder| !pruned(rules, folder)) {
            if paths.iter().any(|p| folder.is_in(p) || p.is_in(folder)) {
                seen.blind.push(folder.clone());
            }
        }
        for (p, file) in disk.files.iter().filter(|(p, _)| paths.iter().any(|asked| p.is_in(asked))) {
            let hidden = seen.blind.iter().any(|folder| p.is_in(folder));
            if !hidden && !pruned(rules, &p.parent()) && matches!(rules.judge(p, file.look.size), Verdict::Synced) {
                seen.files.push((p.clone(), file.look));
            }
        }
        Ok(seen)
    }
}

/// `folder`, or one it is in, is left out whole: a real scan does not enter it.
fn pruned(rules: &Rules, folder: &VaultPath) -> bool {
    !folder.is_root() && (1..).map_while(|n| first_parts(folder, n)).any(|part| rules.prunes(&part))
}

impl Folder for MemoryFolder {
    fn scan(&self, rules: &Rules) -> Result<Seen, FolderError> {
        let seen = self.see(&[VaultPath::root()], rules)?;
        Ok(Seen { skipped: self.disk().skipped.clone(), ..seen })
    }

    fn look_at(&self, paths: &[VaultPath], rules: &Rules) -> Result<Seen, FolderError> {
        self.see(paths, rules)
    }

    fn look(&self, p: &VaultPath) -> Result<Option<Look>, FolderError> {
        let disk = self.disk();
        self.reach(&disk, p)?;
        Ok(disk.files.get(p).map(|file| file.look))
    }

    fn is_free(&self, p: &VaultPath) -> Result<bool, FolderError> {
        let disk = self.disk();
        self.reach(&disk, p)?;
        Ok(!disk.taken(p, None))
    }

    /// What is read is the content of this moment, whatever is written after.
    fn open(&self, p: &VaultPath) -> Result<Box<dyn Read + Send>, FolderError> {
        self.reach(&self.disk(), p)?;
        let hook = {
            let mut disk = self.disk();
            disk.opens += 1;
            let n = disk.opens;
            disk.before_open.remove(&n)
        };
        if let Some(hook) = hook {
            hook(self);
        }
        let disk = self.disk();
        self.reach(&disk, p)?;
        let file = disk.files.get(p).ok_or_else(|| FolderError::NotFound(p.clone()))?;
        Ok(Box::new(Cursor::new(file.bytes.clone())))
    }

    fn stage(&self, p: &VaultPath) -> Result<Box<dyn Staged>, FolderError> {
        let disk = self.disk();
        self.reach(&disk, p)?;
        disk.holds(p)?;
        // Told before everything is received, where it can be.
        if disk.taken(p, Some(p)) {
            return Err(FolderError::Taken(p.clone()));
        }
        Ok(Box::new(Filling { folder: self.clone(), path: p.clone(), bytes: Vec::new() }))
    }

    /// As `store` does it: a move that was done already, by a run killed before it knew, is done; and a folder whose
    /// letters change on a disk of one case takes along all it holds.
    fn rename(&self, from: &VaultPath, to: &VaultPath, expect: Hash) -> Result<Look, FolderError> {
        self.mutate(from, |disk| {
            self.reach(disk, to)?;
            disk.holds(to)?;
            if !disk.files.contains_key(from) && disk.expect(to, expect).is_ok() {
                return Ok(disk.files[to].look);
            }
            disk.expect(from, expect)?;
            let from = disk.respell_folders(from, to);
            if from != *to && (from.is_in(to) || to.is_in(&from)) {
                return Err(FolderError::Taken(to.clone()));
            }
            if disk.taken(to, Some(&from)) {
                return Err(FolderError::Taken(to.clone()));
            }
            let file = disk.files.remove(&from).ok_or(FolderError::NotFound(from))?;
            let look = file.look;
            disk.files.insert(to.clone(), file);
            Ok(look)
        })
    }

    fn trash(&self, p: &VaultPath, expect: Hash) -> Result<(), FolderError> {
        self.mutate(p, |disk| {
            disk.expect(p, expect)?;
            let file = disk.files.remove(p).ok_or_else(|| FolderError::NotFound(p.clone()))?;
            disk.trash.push((p.clone(), file.bytes.to_vec()));
            Ok(())
        })
    }

    fn busy(&self) -> Option<Busy> {
        self.disk().busy
    }
}

impl Disk {
    fn holds(&self, p: &VaultPath) -> Result<(), FolderError> {
        let cannot = p.is_root() || self.cannot_hold.as_ref().is_some_and(|cannot| cannot(p));
        if cannot { Err(FolderError::CannotHold(p.clone())) } else { Ok(()) }
    }

    /// Gives the folders of `from` the letters they have in `to`, as far as they are the same ones, and says where the
    /// file is then.
    fn respell_folders(&mut self, from: &VaultPath, to: &VaultPath) -> VaultPath {
        let mut from = from.clone();
        for n in 1.. {
            let (Some(old), Some(new)) = (first_parts(&from.parent(), n), first_parts(&to.parent(), n)) else { break };
            if self.key(&old) != self.key(&new) {
                break;
            }
            let moved = |p: &VaultPath| match p.as_str().strip_prefix(old.as_str()) {
                Some(rest) if p.is_in(&old) => path(&format!("{new}{rest}")),
                _ => p.clone(),
            };
            from = moved(&from);
            self.files = std::mem::take(&mut self.files).into_iter().map(|(p, file)| (moved(&p), file)).collect();
        }
        from
    }

    /// `p` is there and still has this content.
    fn expect(&self, p: &VaultPath, hash: Hash) -> Result<(), FolderError> {
        let file = self.files.get(p).ok_or_else(|| FolderError::NotFound(p.clone()))?;
        if sha256(&file.bytes) == hash { Ok(()) } else { Err(FolderError::Changed(p.clone())) }
    }
}

/// A file being filled. It is nowhere in the folder until `place`.
struct Filling {
    folder: MemoryFolder,
    path: VaultPath,
    bytes: Vec<u8>,
}

impl Write for Filling {
    fn write(&mut self, part: &[u8]) -> io::Result<usize> {
        if !self.folder.power.is_on() {
            return Err(io::Error::other(CUT));
        }
        if self.folder.disk().full {
            return Err(io::ErrorKind::StorageFull.into());
        }
        self.bytes.extend_from_slice(part);
        Ok(part.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Staged for Filling {
    fn place(self: Box<Self>, expect: Expect, mtime: i64) -> Result<Look, FolderError> {
        let Filling { folder, path, bytes } = *self;
        folder.mutate(&path, |disk| {
            disk.holds(&path)?;
            match expect {
                Expect::Absent if disk.taken(&path, None) => return Err(FolderError::Taken(path.clone())),
                Expect::Absent => {}
                // Gone is changed too: it is not the file expected any more.
                Expect::Holds(hash) => {
                    disk.expect(&path, hash).map_err(|_| FolderError::Changed(path.clone()))?;
                }
            }
            let inode = disk.new_inode();
            let look = Look { size: bytes.len() as u64, mtime_ns: mtime.saturating_mul(1_000_000), inode };
            if let Some(old) = disk.files.insert(path.clone(), File { bytes: bytes.into(), look }) {
                disk.replaced.push((path.clone(), old.bytes.to_vec()));
            }
            Ok(look)
        })
    }
}
