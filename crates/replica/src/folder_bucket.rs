//! A bucket in a folder: a network disk, a USB disk, or a folder of a test. An object is a file, its key the path. The
//! folder itself is never made: when it is missing, its disk is not plugged in.

use std::{
    fs,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use futures::future::{self, BoxFuture};
use logic::lang::{io_reason, tr};
use store::{clean, shared};
use sync::{
    BucketError,
    doors::{Bucket, Created},
};

#[derive(Clone, Debug)]
pub struct FolderBucket {
    root: PathBuf,
    /// Something was in it. The log of a vault is never deleted, so an empty folder is then the one that stays where a
    /// disk was mounted.
    used: Arc<AtomicBool>,
}

impl FolderBucket {
    /// `NoBucket` if the folder does not exist. What killed writes left in it is removed.
    pub fn open(root: &Path) -> Result<FolderBucket, BucketError> {
        if !root.is_dir() {
            return Err(BucketError::NoBucket);
        }
        clean::clean_up(root);
        let bucket = FolderBucket { root: root.to_path_buf(), used: Arc::default() };
        bucket.here().map(|()| bucket)
    }

    /// Where the object is. A key is made of letters, digits, `-` and `_` between `/`: no key leads out of the folder, or
    /// to a file that is not an object.
    fn place(&self, key: &str) -> Result<PathBuf, BucketError> {
        match key.split('/').all(is_part) {
            true => Ok(self.root.join(key)),
            false => Err(bad_key(key)),
        }
    }

    fn here(&self) -> Result<(), BucketError> {
        let holds = fs::read_dir(&self.root).map(|mut entries| entries.next().is_some());
        match holds {
            Ok(true) => self.used.store(true, Ordering::Relaxed),
            Ok(false) if !self.used.load(Ordering::Relaxed) => {}
            _ => {
                let text = tr("the bucket's folder is not there", "le dossier du bucket est absent");
                return Err(BucketError::Offline(text.into()));
            }
        }
        Ok(())
    }

    fn create_now(&self, key: &str, bytes: &[u8]) -> Result<Created, BucketError> {
        let file = self.place(key)?;
        self.here()?;
        let new = shared::create_once(&self.root, &file, bytes).map_err(told)?;
        self.used.store(true, Ordering::Relaxed);
        match new {
            true => Ok(Created::New),
            false => Ok(Created::Taken),
        }
    }

    fn read_now(&self, key: &str, part: Option<(u64, u64)>, max: u64) -> Result<Option<Vec<u8>>, BucketError> {
        let path = self.place(key)?;
        self.here()?;
        let mut file = match fs::File::open(&path) {
            // The disk may have gone just now, and every object with it.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return self.here().map(|()| None),
            file => file.map_err(told)?,
        };
        let size = file.metadata().map_err(told)?.len();
        let (at, len) = part.unwrap_or((0, size));
        if len > max {
            return Err(BucketError::TooLarge);
        }
        if at > 0 {
            file.seek(SeekFrom::Start(at)).map_err(told)?;
        }
        let mut bytes = Vec::with_capacity(len.min(size.saturating_sub(at)) as usize);
        file.take(len).read_to_end(&mut bytes).map_err(told)?;
        Ok(Some(bytes))
    }

    fn list_now(&self, prefix: &str, max: usize) -> Result<Vec<String>, BucketError> {
        let (folder, start) = prefix.rsplit_once('/').map_or((None, prefix), |(folder, start)| (Some(folder), start));
        let dir = folder.map_or_else(|| Ok(self.root.clone()), |folder| self.place(folder))?;
        if !start.is_empty() && !is_part(start) {
            return Err(bad_key(prefix));
        }
        self.here()?;
        let mut found = Vec::new();
        list(&dir, &folder.map_or_else(String::new, |folder| format!("{folder}/")), start, max, &mut found)?;
        self.here().map(|()| found)
    }
}

/// Adds the keys of `dir`, which all start with `above`, in the order of their text: a folder is sorted by its name and
/// the `/` that follows it.
fn list(dir: &Path, above: &str, start: &str, max: usize, found: &mut Vec<String>) -> Result<(), BucketError> {
    let entries = match fs::read_dir(dir) {
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => return Ok(()),
        entries => entries.map_err(told)?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(told)?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        if name.starts_with(start) && is_part(&name) {
            names.push(if entry.file_type().map_err(told)?.is_dir() { format!("{name}/") } else { name });
        }
    }
    names.sort();
    for name in names {
        if found.len() >= max {
            break;
        }
        let key = format!("{above}{name}");
        match name.strip_suffix('/') {
            Some(folder) => list(&dir.join(folder), &key, "", max, found)?,
            None => found.push(key),
        }
    }
    Ok(())
}

fn is_part(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn bad_key(key: &str) -> BucketError {
    BucketError::Other(format!("{key:?}: {}", tr("not the name of an object", "pas le nom d'un objet")))
}

fn told(e: io::Error) -> BucketError {
    use io::ErrorKind::*;
    let why = io_reason(&e);
    match e.kind() {
        PermissionDenied | ReadOnlyFilesystem => BucketError::Refused(why),
        TimedOut => BucketError::Timeout,
        NotConnected
        | NetworkDown
        | NetworkUnreachable
        | HostUnreachable
        | ConnectionReset
        | ConnectionAborted
        | StaleNetworkFileHandle => BucketError::Offline(why),
        Unsupported => BucketError::Other(
            tr(
                "this disk cannot promise that two devices never write the same object",
                "ce disque ne peut pas garantir que deux appareils n'écrivent jamais le même objet",
            )
            .into(),
        ),
        _ => BucketError::Other(why),
    }
}

/// Each answer is ready at once: a disk is waited for where it is asked, on a thread that may wait.
impl Bucket for FolderBucket {
    fn create<'a>(&'a self, key: &'a str, bytes: Vec<u8>) -> BoxFuture<'a, Result<Created, BucketError>> {
        Box::pin(future::lazy(move |_| self.create_now(key, &bytes)))
    }

    fn read<'a>(
        &'a self,
        key: &'a str,
        part: Option<(u64, u64)>,
        max: u64,
    ) -> BoxFuture<'a, Result<Option<Vec<u8>>, BucketError>> {
        Box::pin(future::lazy(move |_| self.read_now(key, part, max)))
    }

    fn list<'a>(&'a self, prefix: &'a str, max: usize) -> BoxFuture<'a, Result<Vec<String>, BucketError>> {
        Box::pin(future::lazy(move |_| self.list_now(prefix, max)))
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), BucketError>> {
        Box::pin(future::lazy(move |_| {
            let path = self.place(key)?;
            self.here()?;
            shared::remove(&path).map_err(told)
        }))
    }
}

#[cfg(test)]
mod tests;
