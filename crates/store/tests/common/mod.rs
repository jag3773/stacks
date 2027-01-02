#![allow(dead_code)]

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use logic::sync::filter::Rules;
use platform::scratch::TempDir;
use sha2::{Digest, Sha256};
use store::{Index, StoreError, Vault, VaultPath};

pub fn path(s: &str) -> VaultPath {
    VaultPath::new(s).unwrap()
}

pub fn paths(list: &[VaultPath]) -> Vec<&str> {
    list.iter().map(|p| p.as_str()).collect()
}

pub fn fixture(name: &str) -> TempDir {
    let root = TempDir::new(name);
    copy(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vault"), &root);
    for (name, bytes) in made_here() {
        fs::write(root.join(name), bytes).unwrap();
    }
    root
}

pub fn made_here() -> Vec<(&'static str, Vec<u8>)> {
    let line = "The keeper counts the ships, writes the weather and goes to bed. [[Pier]] #count\n";
    vec![
        ("CRLF.md", b"---\r\ntags: [dos]\r\nscale: 2\r\n---\r\n# CRLF\r\n\r\nSee [[Pier]].  \r\n\r\nEnd".to_vec()),
        ("Mixed Endings.md", b"# Mixed Endings\r\n\nOne LF, one CRLF.\r\nlast\n".to_vec()),
        ("BOM.md", "\u{feff}---\ntags: [marked]\n---\n# BOM\n\n[[Pier]]\n".as_bytes().to_vec()),
        ("Re\u{301}sume\u{301} NFD.md", "# Decomposed\n\n[[Pier]] caf\u{e9} cafe\u{301}\n".as_bytes().to_vec()),
        ("R\u{e9}sum\u{e9} NFC.md", "# Composed\n\n[[R\u{e9}sum\u{e9} NFD]]\n".as_bytes().to_vec()),
        ("Big.md", format!("# Big\n\n{}", line.repeat(2_000_000 / line.len() + 1)).into_bytes()),
    ]
}

pub fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

pub fn bytes(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                all.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    all.sort();
    all
}

pub struct Setup {
    pub root: TempDir,
    pub cache: TempDir,
    pub vault: Vault,
}

pub fn setup(name: &str) -> Setup {
    let root = fixture(name);
    fs::remove_file(root.join("Big.md")).unwrap();
    let vault = Vault::open(&root).unwrap();
    Setup { cache: TempDir::new(&format!("{name}-cache")), vault, root }
}

pub fn small(name: &str, files: &[(&str, &str)]) -> Setup {
    let root = TempDir::new(name);
    for (file, text) in files {
        write(&root, file, text);
    }
    let vault = Vault::open(&root).unwrap();
    Setup { cache: TempDir::new(&format!("{name}-cache")), vault, root }
}

impl Setup {
    pub fn index(&self) -> Index {
        Index::open(&self.vault, &self.cache).unwrap()
    }
}

#[track_caller]
pub fn same_dump(is: &str, should: &str, when: &str) {
    let only = |a: &str, b: &str| a.lines().filter(|l| !b.lines().any(|m| m == *l)).collect::<Vec<_>>().join("\n");
    assert!(is == should, "{when}\nonly in this index:\n{}\nmissing from it:\n{}", only(is, should), only(should, is));
}

pub fn write(root: &Path, file: &str, text: impl AsRef<[u8]>) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

pub fn touch(path: &Path, seconds: u64) {
    let later = fs::metadata(path).unwrap().modified().unwrap() + std::time::Duration::from_secs(seconds);
    fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
}

pub struct Draw(pub u64);

impl Draw {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, from: &'a [T]) -> &'a T {
        &from[self.below(from.len())]
    }
}

pub fn synced(name: &str, files: &[(&str, &str)]) -> (TempDir, Vault) {
    let root = TempDir::new(name);
    files.iter().for_each(|(file, text)| write(&root, file, text));
    let vault = Vault::for_sync(&root, Rules::parse([""; 0]).unwrap()).unwrap();
    (root, vault)
}

pub fn sum(bytes: impl AsRef<[u8]>) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub fn receive(
    vault: &Vault,
    at: &str,
    text: &str,
    over: Option<&str>,
    ms: i64,
) -> Result<store::synced::Sight, StoreError> {
    let mut file = vault.stage(&path(at))?;
    file.write_all(text.as_bytes()).unwrap();
    file.place(over.map(sum).as_ref(), ms)
}

pub fn text(at: &Path) -> String {
    fs::read_to_string(at).unwrap()
}
