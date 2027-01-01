//! `Vault`: every read and write of the user's files, by their place in the vault. Every write is atomic,
//! says what it expects to replace, and a taken name is refused. Nothing is written under `.obsidian`, but by a vault
//! open for sync (`synced`).

use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

use logic::path::VaultPath;
use platform::atomic::{name_key, place};

use crate::{
    error::StoreError,
    fs::{alone, rename_new, respell, same_file},
    policy::ScanPolicy,
    stamp::{Stamp, read_file, text_of},
    swap::replace_if,
    vault::{name_taken, taken_by_other},
    walk::locate,
};

type Result<T> = std::result::Result<T, StoreError>;

/// What a write expects to find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expect<'a> {
    /// The file with the content that was read. Otherwise `ChangedOnDisk`: read again and merge. Its date and size
    /// would not do: two saves in the same step of the disk's clock can leave them as they were.
    Content(&'a [u8]),
    /// No file. Otherwise `NameTaken`.
    Absent,
}

/// A vault: a folder of notes.
#[derive(Clone, Debug)]
pub struct Vault {
    pub(crate) root: PathBuf,
    /// `root` once every link is followed.
    pub(crate) real: PathBuf,
    pub(crate) policy: ScanPolicy,
}

impl Vault {
    /// The vault in the folder `root`, scanned as `ScanPolicy::for_root` says.
    pub fn open(root: &Path) -> Result<Vault> {
        Vault::with_policy(root, ScanPolicy::for_root(root))
    }

    pub fn with_policy(root: &Path, policy: ScanPolicy) -> Result<Vault> {
        let failed = |e| StoreError::from_io(&VaultPath::root(), e);
        let real = fs::canonicalize(root).map_err(failed)?;
        if !real.is_dir() {
            return Err(failed(io::ErrorKind::NotADirectory.into()));
        }
        Ok(Vault { root: std::path::absolute(root).map_err(failed)?, real, policy })
    }

    /// The vault's folder, as it was given.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The vault's folder once every link is followed: the same for every way to it.
    pub fn real_root(&self) -> &Path {
        &self.real
    }

    pub fn policy(&self) -> &ScanPolicy {
        &self.policy
    }

    /// Where `p` is on the disk, spelled as the disk spells it.
    pub fn absolute(&self, p: &VaultPath) -> PathBuf {
        locate(&self.root, p)
    }

    /// The place in the vault of a path of the disk; `None` outside it.
    pub fn relative(&self, path: &Path) -> Option<VaultPath> {
        let inside = path.strip_prefix(&self.root).or_else(|_| path.strip_prefix(&self.real)).ok()?;
        VaultPath::new(inside.to_str()?).ok()
    }

    pub fn exists(&self, p: &VaultPath) -> bool {
        self.absolute(p).exists()
    }

    pub fn stamp(&self, p: &VaultPath) -> Result<Stamp> {
        fs::metadata(self.absolute(p)).map(|m| Stamp::of(&m)).map_err(|e| StoreError::from_io(p, e))
    }

    pub fn modified(&self, p: &VaultPath) -> Result<SystemTime> {
        fs::metadata(self.absolute(p)).and_then(|m| m.modified()).map_err(|e| StoreError::from_io(p, e))
    }

    pub fn read(&self, p: &VaultPath) -> Result<Vec<u8>> {
        self.read_stamped(p).map(|(bytes, _)| bytes)
    }

    /// The content with the state it was read in, to give back to `write_expecting`.
    pub fn read_stamped(&self, p: &VaultPath) -> Result<(Vec<u8>, Stamp)> {
        read_file(&self.absolute(p)).map_err(|e| match e.kind() {
            io::ErrorKind::InvalidInput => StoreError::NotAFile(p.clone()),
            _ => StoreError::from_io(p, e),
        })
    }

    /// The text of a note, as written: byte-order mark and line endings included.
    pub fn read_text(&self, p: &VaultPath) -> Result<String> {
        self.read_text_stamped(p).map(|(text, _)| text)
    }

    pub fn read_text_stamped(&self, p: &VaultPath) -> Result<(String, Stamp)> {
        let (bytes, stamp) = self.read_stamped(p)?;
        text_of(bytes).map(|text| (text, stamp)).ok_or_else(|| StoreError::NotText(p.clone()))
    }

    /// Replaces the content of a file, or creates it and its folders (`NameTaken` if the name exists in other
    /// letters). For what is not merged; a note being
    /// edited goes through `write_expecting`.
    pub fn write(&self, p: &VaultPath, bytes: &[u8]) -> Result<()> {
        let path = self.writable(p)?;
        if path.symlink_metadata().is_err() {
            return self.write_expecting(p, bytes, Expect::Absent).map(drop);
        }
        self.put(p, &path, bytes, |staged, real| fs::rename(staged, real).map_err(|e| StoreError::from_io(p, e)))
            .map(drop)
    }

    /// Writes the file if it is still as expected, and returns its new state. The check comes last, as the file
    /// takes its place.
    // ponytail: on Windows and on disks that cannot exchange two files, a program that writes between that
    // check and the rename is overwritten; it lasts some microseconds.
    pub fn write_expecting(&self, p: &VaultPath, bytes: &[u8], expect: Expect<'_>) -> Result<Stamp> {
        let path = self.writable(p)?;
        match expect {
            Expect::Absent => {
                self.make_folder(p, &path)?;
                self.refuse_taken(p, &path)?;
                self.put(p, &path, bytes, |staged, real| {
                    rename_new(staged, real).map_err(|e| StoreError::from_io(p, e))
                })
            }
            Expect::Content(was) => {
                let size = |real: &Path| fs::metadata(real).is_ok_and(|m| m.len() == was.len() as u64);
                let same = |real: &Path| size(real) && read_file(real).is_ok_and(|(now, _)| now == was);
                if !same(&path) {
                    return Err(StoreError::ChangedOnDisk(p.clone()));
                }
                self.put(p, &path, bytes, |staged, real| {
                    match replace_if(staged, real, same).map_err(|e| StoreError::from_io(p, e))? {
                        true => Ok(()),
                        false => Err(StoreError::ChangedOnDisk(p.clone())),
                    }
                })
            }
        }
    }

    /// Creates a file, and its folders. `NameTaken` if something has this name, whatever its case or accent
    /// encoding.
    pub fn create(&self, p: &VaultPath, bytes: &[u8]) -> Result<Stamp> {
        self.write_expecting(p, bytes, Expect::Absent)
    }

    /// Moves or renames a file or a folder, creating the folders it goes to. `NameTaken` rather than
    /// replace; the case or accents of its own name may change.
    pub fn rename(&self, from: &VaultPath, to: &VaultPath) -> Result<()> {
        let (old, new) = (self.writable(from)?, self.writable(to)?);
        old.symlink_metadata().map_err(|e| StoreError::from_io(from, e))?;
        if from == to {
            return Ok(());
        }
        platform::atomic::allowed(&new).map_err(|e| StoreError::from_io(to, e))?;
        self.make_folder(to, &new)?;
        let _alone = alone(&old);
        if taken_by_other(&old, &new) {
            return Err(StoreError::NameTaken(to.clone()));
        }
        let moved = if same_file(&old, &new) { respell(&old, &new) } else { rename_new(&old, &new) };
        moved.map_err(|e| StoreError::from_io(to, e))
    }

    /// Moves a file or a folder to `.trash`, under a free name, and returns where it is now.
    pub fn trash(&self, p: &VaultPath) -> Result<VaultPath> {
        let path = self.writable(p)?;
        let _alone = alone(&path);
        let gone = crate::vault::trash(&self.root, &path).map_err(|e| StoreError::from_io(p, e))?;
        self.relative(&gone).ok_or_else(|| StoreError::Outside(p.clone()))
    }

    /// `trash`, unless another program wrote the file since it was read as `was`: it comes back then, and the error is
    /// `ChangedOnDisk`. It is looked at once it is out of reach, so that no write falls between the look and the move.
    pub fn trash_as_read(&self, p: &VaultPath, was: &[u8]) -> Result<VaultPath> {
        let trashed = self.trash(p)?;
        let gone = self.absolute(&trashed);
        if fs::read(&gone).is_ok_and(|now| now == was) {
            return Ok(trashed);
        }
        // That program may have made it again already: the newer one stays, this one is in the trash.
        crate::vault::rename(&gone, &self.absolute(p)).ok();
        Err(StoreError::ChangedOnDisk(p.clone()))
    }

    /// Where `p` is on the disk, if it may be written. Refused: the vault's folder itself, anything under `.obsidian`
    /// (but for sync, whose user decides of it by a rule), and what a link takes out of the vault, unless the scan
    /// follows such links (`ScanPolicy::follow_outside_root`): what is shown as a note of the vault can be edited as one.
    pub(crate) fn writable(&self, p: &VaultPath) -> Result<PathBuf> {
        let outside = || Err(StoreError::Outside(p.clone()));
        let settings = |part: &str| self.policy.sync.is_none() && name_key(part) == ".obsidian";
        if p.is_root() || p.as_str().split('/').any(settings) {
            return outside();
        }
        let path = self.absolute(p);
        // The deepest part that exists tells where the rest will go.
        let real = path.ancestors().find_map(|at| fs::canonicalize(at).ok()).unwrap_or_default();
        let inside = real.strip_prefix(&self.real);
        if inside.as_ref().unwrap_or(&real.as_path()).components().any(|c| settings(&c.as_os_str().to_string_lossy())) {
            return outside();
        }
        if inside.is_err() && !self.policy.follow_outside_root {
            return outside();
        }
        Ok(path)
    }

    /// Creates the folders `p` goes in.
    fn make_folder(&self, p: &VaultPath, path: &Path) -> Result<()> {
        let Some(dir) = path.parent().filter(|dir| !dir.is_dir()) else { return Ok(()) };
        fs::create_dir_all(dir).map_err(|e| StoreError::from_io(&p.parent(), e))
    }

    pub(crate) fn refuse_taken(&self, p: &VaultPath, path: &Path) -> Result<()> {
        let taken = path.parent().and_then(|dir| name_taken(dir, p.name()));
        if taken.is_some() { Err(StoreError::NameTaken(p.clone())) } else { Ok(()) }
    }

    /// Writes `bytes` beside `path`, then lets `swap` put them in place.
    fn put(
        &self,
        p: &VaultPath,
        path: &Path,
        bytes: &[u8],
        swap: impl FnOnce(&Path, &Path) -> Result<()>,
    ) -> Result<Stamp> {
        put(path, bytes, swap).map_err(|e| match e {
            Failed::Told(e) => e,
            Failed::Disk(e) => StoreError::from_io(p, e),
        })
    }
}

/// Writes `bytes` beside `path`, then lets `swap` put them in place, the app's other processes kept out.
fn put<E>(path: &Path, bytes: &[u8], swap: impl FnOnce(&Path, &Path) -> std::result::Result<(), E>) -> Placed<E> {
    place(
        path,
        |file| Ok(file.write_all(bytes)?),
        |staged, real| {
            let _alone = alone(real);
            // The state of our own file, not of what another program may write a moment later.
            let stamp = Stamp::of(&fs::metadata(staged)?);
            swap(staged, real).map_err(Failed::Told)?;
            Ok(stamp)
        },
    )
}

/// `Vault::write_expecting` for a path of the disk: writes `bytes` if the file still holds `was` (`None`: if there
/// is still no file), and says whether it did.
pub(crate) fn write_over(path: &Path, was: Option<&[u8]>, bytes: &[u8]) -> io::Result<bool> {
    // `None`: another program was there first.
    let done = put(path, bytes, |staged, real| {
        let placed = match was {
            Some(was) => replace_if(staged, real, |file| fs::read(file).is_ok_and(|now| now == was)),
            None => match rename_new(staged, real) {
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
                done => done.map(|()| true),
            },
        };
        if placed.map_err(Some)? { Ok(()) } else { Err(None) }
    });
    match done {
        Ok(_) => Ok(true),
        Err(Failed::Told(None)) => Ok(false),
        Err(Failed::Told(Some(e)) | Failed::Disk(e)) => Err(e),
    }
}

type Placed<E> = std::result::Result<Stamp, Failed<E>>;

/// An error on the way of `place`: from the disk, or one that says what happened already.
enum Failed<E> {
    Disk(io::Error),
    Told(E),
}

impl<E> From<io::Error> for Failed<E> {
    fn from(e: io::Error) -> Self {
        Failed::Disk(e)
    }
}
