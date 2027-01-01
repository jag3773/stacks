//! The library on a real vault, with a server on this computer and PDFium: what the traits promise, and whole
//! journeys through them.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

#[path = "../../../pdf/tests/common/mod.rs"]
mod made;
#[path = "../../../../xtask/src/make_vault.rs"]
mod make_vault;

mod documents;
mod doors;
mod editor;
mod hostile;
mod index_lost;
mod journeys;
mod killed;
mod large;
mod names;
mod parabloom;
mod reading;
mod series;
mod server;
mod tablet;
mod to_kill;
mod together;
mod two_programs;
mod vault;

use std::{collections::BTreeMap, fs, path::Path, sync::Arc};

use futures::executor::block_on;
use host::{IndexedVault, Shelf, VaultIndex};
use logic::{front::get_property, path::VaultPath};
use platform::scratch::TempDir;
use server::Server;

fn path(p: &str) -> VaultPath {
    VaultPath::new(p).unwrap()
}

/// Another program writes a file.
fn put(root: &Path, file: &str, bytes: impl AsRef<[u8]>) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Every file under `root` and its bytes.
fn all_files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let (mut all, mut dirs) = (BTreeMap::new(), vec![root.to_path_buf()]);
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
                all.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    all
}

/// A vault in a temporary folder, and its index in another.
struct Disk {
    root: TempDir,
    index: Arc<VaultIndex>,
    _cache: TempDir,
}

fn disk(files: &[(&str, &str)]) -> Disk {
    let (root, cache) = (TempDir::new("host"), TempDir::new("host-cache"));
    files.iter().for_each(|(file, text)| put(&root, file, text));
    let index = VaultIndex::open_in(&root, &cache).unwrap();
    index.catch_up().unwrap();
    Disk { index: Arc::new(index), root, _cache: cache }
}

impl Disk {
    fn vault(&self) -> IndexedVault {
        IndexedVault::new(self.index.clone())
    }

    /// The library, with `server` for the whole network.
    fn shelf(&self, server: &Server) -> Shelf {
        Shelf::with_network(self.index.clone(), server.network()).unwrap()
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}, in {:?}", self.names()))
    }

    fn prop(&self, note: &str, key: &str) -> String {
        get_property(&self.text(note), key).map(|v| v.text()).unwrap_or_default()
    }

    /// Every file and its bytes, hidden ones included.
    fn files(&self) -> BTreeMap<String, Vec<u8>> {
        all_files(&self.root)
    }

    fn names(&self) -> Vec<String> {
        self.files().into_keys().collect()
    }

    /// The files a user sees.
    fn visible(&self) -> BTreeMap<String, Vec<u8>> {
        self.files().into_iter().filter(|(name, _)| !name.starts_with('.')).collect()
    }

    /// The index knows the vault as it is: a full look finds nothing new.
    #[track_caller]
    fn index_is_current(&self) {
        let stats = self.index.write(|index| index.refresh()).unwrap();
        assert_eq!((stats.reparsed, stats.removed), (0, 0), "the index was behind");
    }
}
