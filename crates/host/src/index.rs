//! The index of one vault, as several parts of a program share it: the app's lists, the library, searches.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use platform::config;
use store::{Index, StoreError, Vault, clean, index::Progress, relink::renaming_alone};

/// Two connections to the index, each used by one thread at a time: a question does not wait for a refresh.
/// A program opens one of these for a vault and shares it (`Arc`): a rename notes what it does in a file named
/// after the process, so two would write over each other's.
pub struct VaultIndex {
    vault: Vault,
    cache: PathBuf,
    writer: Mutex<Index>,
    reader: Mutex<Reader>,
    /// Held while files change name: what is saved meanwhile waits for its new name.
    gate: Mutex<()>,
    /// When the vault was last looked at for a question the index had no answer to, and how long it took.
    looked: Mutex<Option<(Instant, Duration)>>,
}

struct Reader {
    index: Index,
    /// The database the writer was at when this one was opened: see `Index::renewed`.
    of: usize,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// While it is kept, no other program of this computer works on the vault's library by itself. The system gives the
/// place back if the program dies. Nothing inside when the place could not be locked: one works without it.
pub struct Automating {
    _place: Option<fs::File>,
}

impl VaultIndex {
    /// The index of the vault at `root`, in the system's cache folder. It may be empty or behind: see
    /// `catch_up`.
    pub fn open(root: &Path) -> Result<VaultIndex, StoreError> {
        // Without a cache folder everything still works: the index is made again at each launch.
        VaultIndex::open_in(root, &config::cache_dir()).or_else(|_| {
            VaultIndex::open_in(root, &std::env::temp_dir().join(format!("stacks-index-{}", std::process::id())))
        })
    }

    pub fn open_in(root: &Path, cache: &Path) -> Result<VaultIndex, StoreError> {
        let vault = Vault::open(root)?;
        let (writer, reader) = (Index::attach(&vault, cache)?, Index::attach(&vault, cache)?);
        Ok(VaultIndex {
            vault,
            cache: cache.to_path_buf(),
            writer: Mutex::new(writer),
            reader: Mutex::new(Reader { index: reader, of: 0 }),
            gate: Mutex::default(),
            looked: Mutex::default(),
        })
    }

    /// What a launch does once: removes what a killed write left, ends a rename that was cut short, and takes
    /// in what changed on the disk since.
    pub fn catch_up(&self) -> Result<(), StoreError> {
        self.catch_up_with(&mut |_| {})
    }

    /// `catch_up`, telling `progress` how far it is: the first time, every note is read.
    pub fn catch_up_with(&self, progress: &mut dyn FnMut(Progress)) -> Result<(), StoreError> {
        clean::clean_up(self.vault.root());
        // Not for the reading: a rename of another program would wait for the whole vault.
        self.renaming(Index::finish_renames)?;
        self.write(|index| index.refresh_with(progress).map(drop))
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// A refresh may hold it for long. Never ask for `write` or `read` inside it.
    pub fn write<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        let mut writer = lock(&self.writer);
        let done = act(&mut writer);
        self.follow(&writer);
        done
    }

    /// `write`, while no other process renames in this vault: for a rename, and the `refresh` before it. The other is
    /// waited for before the index is taken, so what is saved meanwhile does not wait too.
    pub fn renaming<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        let file = lock(&self.reader).index.file().to_path_buf();
        let _alone = renaming_alone(&file);
        self.write(act)
    }

    /// The place of the one program that may work on the library without being asked, or `None` while another has it:
    /// two copies of the app would look up, send and say everything twice.
    pub fn automating(&self) -> Option<Automating> {
        let file = lock(&self.reader).index.file().with_file_name("automation.lock");
        let Ok(place) = fs::File::options().create(true).append(true).open(file) else {
            return Some(Automating { _place: None });
        };
        match place.try_lock() {
            Err(fs::TryLockError::WouldBlock) => None,
            Err(fs::TryLockError::Error(_)) => Some(Automating { _place: None }),
            Ok(()) => Some(Automating { _place: Some(place) }),
        }
    }

    /// A question for the index. When it is found damaged, it is made again first, from the whole vault.
    pub fn read<T>(&self, ask: impl Fn(&Index) -> T) -> T {
        let answer = {
            let reader = lock(&self.reader);
            let answer = ask(&reader.index);
            if !reader.index.is_damaged() {
                return answer;
            }
            answer
        };
        let mended = self.write(|index| {
            // Another thread may have been quicker.
            if lock(&self.reader).index.is_damaged() {
                index.set_damaged();
                return index.refresh().is_ok();
            }
            true
        });
        if mended { ask(&lock(&self.reader).index) } else { answer }
    }

    /// The reader goes to the new database when the writer had to make one: it still has the old file open.
    fn follow(&self, writer: &Index) {
        let mut reader = lock(&self.reader);
        if reader.of != writer.renewed()
            && let Ok(index) = Index::attach(&self.vault, &self.cache)
        {
            *reader = Reader { index, of: writer.renewed() };
        }
    }

    /// Looks at the whole vault for what the index was not told of, for a question it had no answer to at `asked`. It
    /// says whether to ask again. It does not look before ten times what the last look took, or a note full of broken
    /// links would never end.
    pub(crate) fn look_again(&self, asked: Instant) -> bool {
        let mut looked = lock(&self.looked);
        if let Some((at, took)) = *looked {
            // Another thread looked while this one waited for its turn.
            if at >= asked {
                return true;
            }
            if at.elapsed() < took * 10 {
                return false;
            }
        }
        let start = Instant::now();
        let done = self.write(Index::refresh).is_ok();
        *looked = Some((Instant::now(), start.elapsed()));
        done
    }

    /// While it is held, no file changes name. Never ask for `write` with it in hand: a rename takes the two in
    /// the other order.
    pub fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.gate)
    }
}
