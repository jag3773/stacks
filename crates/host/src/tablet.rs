//! The files outside the vault and the commands the round trip with a tablet needs.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, UNIX_EPOCH},
};

use futures::{FutureExt, channel::oneshot, future::BoxFuture};
use library::{
    roundtrip::{FileStat, TabletHost},
    traits::LibraryError,
};
use logic::{lang::io_reason, path::VaultPath};
use platform::{atomic, shell, temp};
use store::{
    fs::{rename_new, replace_if},
    walk::locate,
};

/// This computer. Commands run in `folder`, the vault's.
pub struct Computer {
    folder: PathBuf,
}

impl Computer {
    pub fn new(folder: &Path) -> Computer {
        Computer { folder: folder.to_path_buf() }
    }
}

fn failed(path: &str) -> impl Fn(io::Error) -> LibraryError {
    move |e| LibraryError::Io(format!("{path}: {}", io_reason(&e)))
}

fn stat_of(path: &Path) -> Option<FileStat> {
    let meta = fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    let since = meta.modified().ok()?.duration_since(UNIX_EPOCH).unwrap_or_default();
    Some(FileStat { size: meta.len(), mtime_ms: since.as_millis() as u64 })
}

/// `work` on a thread of its own: it may last minutes, and is rare.
fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> oneshot::Receiver<T> {
    let (done, result) = oneshot::channel();
    thread::spawn(move || done.send(work()).ok());
    result
}

impl TabletHost for Computer {
    /// The file of this name that is there, even if a sync wrote its accents in the other encoding.
    fn join(&self, dir: &str, name: &str) -> String {
        let dir = Path::new(dir);
        let place = VaultPath::new(name).map_or_else(|_| dir.join(name), |name| locate(dir, &name));
        place.to_string_lossy().into_owned()
    }

    fn read_file(&self, path: &str) -> Result<Vec<u8>, LibraryError> {
        fs::read(path).map_err(failed(path))
    }

    fn write_file(&self, path: &str, bytes: &[u8], replaces: Option<FileStat>) -> Result<bool, LibraryError> {
        let place = Path::new(path);
        let swap = |staged: &Path, real: &Path| match replaces {
            Some(known) => match replace_if(staged, real, |file| stat_of(file) == Some(known))? {
                true => Ok(()),
                false => Err(io::ErrorKind::AlreadyExists.into()),
            },
            None => rename_new(staged, real),
        };
        match atomic::place(place, |file| file.write_all(bytes), swap) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            done => done.map(|()| true).map_err(failed(path)),
        }
    }

    fn stat(&self, path: &str) -> Option<FileStat> {
        stat_of(Path::new(path))
    }

    fn is_directory(&self, path: &str) -> bool {
        Path::new(path).is_dir()
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, LibraryError> {
        let mut names = Vec::new();
        for entry in fs::read_dir(dir).map_err(failed(dir))? {
            let entry = entry.map_err(failed(dir))?;
            // A name that is not Unicode cannot be given back to the disk as text.
            let name = entry.file_name().into_string().ok().filter(|_| entry.path().is_file());
            names.extend(name);
        }
        names.sort();
        Ok(names)
    }

    fn temp_dir(&self) -> Result<String, LibraryError> {
        let dir = temp::folder().map_err(failed("temp"))?;
        Ok(dir.to_string_lossy().into_owned())
    }

    fn remove_dir(&self, path: &str) {
        temp::remove(Path::new(path));
    }

    fn run<'a>(
        &'a self,
        command: &'a str,
        timeout_ms: u64,
    ) -> BoxFuture<'a, Result<(Option<i32>, String), LibraryError>> {
        let (text, folder) = (command.to_string(), self.folder.clone());
        let done = aside(move || shell::run(&text, &folder, Duration::from_millis(timeout_ms)));
        async move {
            let stopped = || Err(io::Error::other("the command's thread stopped"));
            done.await.unwrap_or_else(|_| stopped()).map_err(failed(command))
        }
        .boxed()
    }

    fn quote(&self, path: &str) -> String {
        shell::quote(path)
    }

    fn wait(&self, ms: u64) -> BoxFuture<'_, ()> {
        aside(move || thread::sleep(Duration::from_millis(ms))).map(drop).boxed()
    }
}
