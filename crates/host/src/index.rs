use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use platform::config;
use store::{Index, StoreError, Vault, clean, index::Progress, relink::renaming_alone};

pub struct VaultIndex {
    vault: Vault,
    cache: PathBuf,
    writer: Mutex<Index>,
    reader: Mutex<Reader>,
    gate: Mutex<()>,
    looked: Mutex<Option<(Instant, Duration)>>,
}

struct Reader {
    index: Index,
    of: usize,
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Automating {
    _place: Option<fs::File>,
}

impl VaultIndex {
    pub fn open(root: &Path) -> Result<VaultIndex, StoreError> {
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

    pub fn catch_up(&self) -> Result<(), StoreError> {
        self.catch_up_with(&mut |_| {})
    }

    pub fn catch_up_with(&self, progress: &mut dyn FnMut(Progress)) -> Result<(), StoreError> {
        clean::clean_up(self.vault.root());
        self.renaming(Index::finish_renames)?;
        self.write(|index| index.refresh_with(progress).map(drop))
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    pub fn write<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        let mut writer = lock(&self.writer);
        let done = act(&mut writer);
        self.follow(&writer);
        done
    }

    pub fn renaming<T>(&self, act: impl FnOnce(&mut Index) -> T) -> T {
        let file = lock(&self.reader).index.file().to_path_buf();
        let _alone = renaming_alone(&file);
        self.write(act)
    }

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
            if lock(&self.reader).index.is_damaged() {
                index.set_damaged();
                return index.refresh().is_ok();
            }
            true
        });
        if mended { ask(&lock(&self.reader).index) } else { answer }
    }

    fn follow(&self, writer: &Index) {
        let mut reader = lock(&self.reader);
        if reader.of != writer.renewed()
            && let Ok(index) = Index::attach(&self.vault, &self.cache)
        {
            *reader = Reader { index, of: writer.renewed() };
        }
    }

    pub(crate) fn look_again(&self, asked: Instant) -> bool {
        let mut looked = lock(&self.looked);
        if let Some((at, took)) = *looked {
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

    pub fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.gate)
    }
}
