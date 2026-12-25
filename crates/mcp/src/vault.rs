//! The vault an agent works on: the index the app would have, refreshed when the disk changes,
//! and the rule that nothing is reached outside that folder.

use std::{
    fs, io,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use host::VaultIndex;
use sha2::{Digest, Sha256};

use {
    logic::note::Note,
    logic::{markdown, rank, wiki},
    platform::signal::Signal,
    store::{
        Index, StoreError, VaultPath,
        relink::Relinked,
        vault::{self, Watching},
    },
};

use super::disk;

/// One open vault. The watcher is kept so it lives as long as the server does.
pub struct Vault {
    pub root: PathBuf,
    pub notes: Vec<Note>,
    pub dirs: Vec<PathBuf>,
    pub diagrams: Vec<PathBuf>,
    pub pictures: Vec<PathBuf>,
    pub tables: Vec<PathBuf>,
    pub attachments: Vec<PathBuf>,
    pub unreadable: Vec<(PathBuf, io::ErrorKind)>,
    fingerprint: u64,
    signal: Arc<Signal>,
    watcher: Option<Watching>,
    /// The index the app keeps too, opened by the first tool that needs it: this process has only this one.
    index: Option<Arc<VaultIndex>>,
}

/// What a new name did to the other notes: how many were rewritten, how many could not be.
#[derive(Default)]
pub struct Followed {
    pub rewritten: usize,
    pub failed: usize,
}

impl Vault {
    /// Opens `root` and reads it. The error is a sentence an agent can act on.
    pub fn open(root: PathBuf) -> Result<Self, String> {
        if !root.exists() {
            return Err("not found".into());
        }
        if !root.is_dir() {
            return Err("not a folder".into());
        }
        let signal = Arc::new(Signal::default());
        let watcher = vault::watch(&root, signal.clone());
        let mut vault = Vault {
            root,
            notes: Vec::new(),
            dirs: Vec::new(),
            diagrams: Vec::new(),
            pictures: Vec::new(),
            tables: Vec::new(),
            attachments: Vec::new(),
            unreadable: Vec::new(),
            fingerprint: 0,
            signal,
            watcher,
            index: None,
        };
        vault.rescan();
        if vault.unreadable.iter().any(|(path, _)| path == &vault.root) {
            return Err(disk_kind(vault.unreadable[0].1));
        }
        Ok(vault)
    }

    pub fn index(&mut self) -> Result<Arc<VaultIndex>, String> {
        if let Some(index) = &self.index {
            return Ok(index.clone());
        }
        let index = Arc::new(VaultIndex::open(&self.root).map_err(|e| e.to_string())?);
        self.index = Some(index.clone());
        Ok(index)
    }

    /// Changes names through the index, as the app does: alone among the programs that rename in this vault, with a
    /// journal that ends what a kill cut short, and without writing over what another program saved meanwhile.
    fn renaming(&mut self, act: impl FnOnce(&mut Index) -> Result<Relinked, StoreError>) -> Result<Followed, String> {
        let done = self.index()?.renaming(|index| {
            index.finish_renames()?;
            index.refresh()?;
            act(index)
        });
        self.rescan();
        let done = done.map_err(|e| e.to_string())?;
        Ok(Followed { rewritten: done.rewritten.len(), failed: done.failed.len() })
    }

    /// Gives a file another name or folder, and rewrites the links that would no longer reach what they did. With
    /// `retitle`, the title of a note that was its name follows; if it cannot, that counts as a failure.
    pub fn rename(&mut self, from: &Path, to: &Path, retitle: bool) -> Result<Followed, String> {
        let (old, new) = (self.place(from)?, self.place(to)?);
        self.renaming(|index| {
            let mut done = index.rename_and_relink(&old, &new)?;
            if retitle {
                if let Err(e) = vault::retitle(to, &vault::stem(from), &vault::stem(to)) {
                    done.failed.push((new.clone(), StoreError::Io(new.clone(), e)));
                }
                index.apply(std::slice::from_ref(&new))?;
            }
            Ok(done)
        })
    }

    /// Heading `was` of a note is now `now`: the links to it follow.
    pub fn follow_heading(&mut self, note: &Path, was: &str, now: &str) -> Result<Followed, String> {
        let note = self.place(note)?;
        self.renaming(|index| index.follow_heading(&note, was, now))
    }

    fn place(&mut self, path: &Path) -> Result<VaultPath, String> {
        // `--vault` may have been given relative.
        let path = std::path::absolute(path).map_err(disk)?;
        self.index()?.vault().relative(&path).ok_or_else(|| "a path cannot leave the vault".to_string())
    }

    /// Rereads the vault when another program changed it, or when it cannot be watched.
    pub fn refresh(&mut self) {
        let raised = self.signal.take();
        let now = vault::fingerprint(&self.root);
        if raised || self.watcher.is_none() || now != self.fingerprint {
            self.rescan();
        }
    }

    pub fn rescan(&mut self) {
        let (notes, dirs, files, unreadable) = vault::rescan_full(&self.root, &self.notes);
        let mut diagrams = Vec::new();
        let mut pictures = Vec::new();
        let mut tables = Vec::new();
        let mut attachments = Vec::new();
        for path in files {
            if vault::is_table(&path) {
                tables.push(path);
            } else if vault::is_attachment(&path) || vault::is_base(&path) {
                attachments.push(path);
            } else if is_diagram(&path) {
                diagrams.push(path);
            } else {
                pictures.push(path);
            }
        }
        self.notes = notes;
        self.dirs = dirs;
        self.diagrams = diagrams;
        self.pictures = pictures;
        self.tables = tables;
        self.attachments = attachments;
        self.unreadable = unreadable;
        self.fingerprint = vault::fingerprint(&self.root);
    }

    /// `note` as a `[[link]]` would write it (a name, then an alias), or a path inside the vault.
    /// A template answers no link.
    pub fn find_note(&self, note: &str) -> Result<&Note, String> {
        if looks_like_path(note) {
            let path = self.inside(note, false)?;
            return self.notes.iter().find(|n| n.path == path).ok_or_else(|| format!("no note at `{note}`"));
        }
        let name = markdown::WikiLink::parse(note).target();
        if name.is_empty() {
            return Err("the note's name is empty".into());
        }
        wiki::resolve(&self.notes, name, |n| vault::in_templates(&self.root, &n.path)).ok_or_else(|| self.missing(name))
    }

    fn missing(&self, name: &str) -> String {
        match suggest(&self.notes, name) {
            Some(other) => format!("no note named `{name}`; did you mean `{other}`?"),
            None => format!("no note named `{name}`"),
        }
    }

    /// A path that stays in the vault. `trash` allows the `.trash` folder and nothing else hidden.
    /// The answer is under `root` as given, like the index: canonical paths (`/private/var` on
    /// macOS, `\\?\C:` on Windows) serve only to check where a link leads.
    pub fn inside(&self, raw: &str, trash: bool) -> Result<PathBuf, String> {
        if raw.contains('\0') || raw.split(['/', '\\']).any(|part| part == "..") {
            return Err("a path cannot leave the vault".into());
        }
        let given = Path::new(raw);
        if given.is_absolute() && !given.starts_with(&self.root) {
            return Err("a path cannot leave the vault".into());
        }
        let joined = if given.is_absolute() { given.to_path_buf() } else { self.root.join(given) };
        let root = self.root.canonicalize().map_err(disk)?;
        let rel = joined
            .strip_prefix(&self.root)
            .or_else(|_| joined.strip_prefix(&root))
            .map_err(|_| "a path cannot leave the vault".to_string())?;
        let mut cur = root.clone();
        for (depth, component) in rel.components().enumerate() {
            let Component::Normal(name) = component else {
                return Err("a path cannot leave the vault".into());
            };
            let name = name.to_string_lossy();
            if name.starts_with('.') && !(trash && depth == 0 && name == ".trash") {
                return Err("hidden folders are not part of the vault".into());
            }
            cur.push(name.as_ref());
            if cur.symlink_metadata().is_ok_and(|meta| meta.file_type().is_symlink()) {
                let target = cur.canonicalize().map_err(disk)?;
                if !target.starts_with(&root) {
                    return Err("a path cannot leave the vault".into());
                }
                cur = target;
            }
        }
        Ok(self.root.join(rel))
    }

    /// A file of the vault named `name` (a note, a diagram, a picture), or a relative path.
    pub fn find_file(&self, name: &str) -> Result<PathBuf, String> {
        if looks_like_path(name) {
            let path = self.inside(name, false)?;
            return path.is_file().then_some(path).ok_or_else(|| format!("no file at `{name}`"));
        }
        if let Ok(note) = self.find_note(name) {
            return Ok(note.path.clone());
        }
        let want = name.to_lowercase();
        self.files()
            .into_iter()
            .find(|path| path.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == want))
            .ok_or_else(|| format!("no file named `{name}`"))
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.diagrams.iter().chain(&self.pictures).chain(&self.tables).chain(&self.attachments).cloned().collect()
    }

    pub fn is_template(&self, note: &Note) -> bool {
        vault::in_templates(&self.root, &note.path)
    }
}

fn looks_like_path(note: &str) -> bool {
    note.contains('/')
        || note.contains('\\')
        || note.to_lowercase().ends_with(".md")
        || note.to_lowercase().ends_with(".svg")
}

/// A Stacks diagram, including one this build can only open read-only.
fn is_diagram(path: &Path) -> bool {
    if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case("svg")) {
        return false;
    }
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    logic::diagram::Diagram::from_svg(&text).is_some() || logic::diagram::Diagram::newer(&text)
}

/// The note whose name is closest to `query`, when one clearly contains the other.
fn suggest(notes: &[Note], query: &str) -> Option<String> {
    let q = query.to_lowercase();
    let mut best: Option<(i32, &str)> = None;
    for note in notes {
        let name = note.name.to_lowercase();
        if name == q {
            continue;
        }
        let score = if name.contains(&q) || (!q.is_empty() && q.contains(&name) && name.chars().count() >= 3) {
            2000 - (name.len() as i32 - q.len() as i32).abs()
        } else {
            rank::fuzzy(&q, &name).filter(|score| *score > 0).unwrap_or(i32::MIN)
        };
        if score == i32::MIN {
            continue;
        }
        if best.is_none_or(|(so_far, _)| score > so_far) {
            best = Some((score, note.name.as_str()));
        }
    }
    best.filter(|(score, _)| *score > 0).map(|(_, name)| name.to_string())
}

pub use store::vault::rel;

pub fn folder(root: &Path, path: &Path) -> String {
    path.parent()
        .and_then(|dir| dir.strip_prefix(root).ok())
        .map(|dir| dir.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

pub fn unix(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Hash of the file as it is on disk. `edit_note` refuses a revision that is no longer this.
pub fn revision(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

pub fn read_text(path: &Path) -> Result<(String, String), String> {
    let text = fs::read_to_string(path).map_err(disk)?;
    let rev = revision(text.as_bytes());
    Ok((text, rev))
}

/// A file `name.extension` (ignoring case) already in `dir`.
pub fn name_taken(dir: &Path, name: &str, extension: &str) -> Option<PathBuf> {
    vault::name_taken(dir, &format!("{name}.{extension}"))
}

fn disk_kind(kind: io::ErrorKind) -> String {
    disk(io::Error::from(kind))
}
