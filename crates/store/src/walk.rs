use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use logic::path::VaultPath;
use unicode_normalization::{UnicodeNormalization, is_nfc};

use crate::policy::{EntryInfo, ScanPolicy, Verdict};

const BATCH: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: VaultPath,
    pub disk: PathBuf,
    pub folder: bool,
    pub size: u64,
    pub mtime_ns: i64,
    pub verdict: Verdict,
}

impl Entry {
    pub fn disk_name(&self) -> String {
        self.disk.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WalkReport {
    pub unreadable: Vec<(VaultPath, io::ErrorKind)>,
    pub twins: Vec<PathBuf>,
    pub links: Vec<VaultPath>,
    pub unnamed: Vec<PathBuf>,
    pub partly: Vec<VaultPath>,
}

struct Folder {
    path: VaultPath,
    disk: PathBuf,
    real: PathBuf,
}

pub fn walk(root: &Path, policy: &ScanPolicy, sink: &mut dyn FnMut(Vec<Entry>)) -> WalkReport {
    walk_from(root, &VaultPath::root(), root, policy, sink)
}

pub fn walk_from(
    root: &Path,
    start: &VaultPath,
    disk: &Path,
    policy: &ScanPolicy,
    sink: &mut dyn FnMut(Vec<Entry>),
) -> WalkReport {
    let real = |path: &Path| fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let (real_root, real_start) = (real(root), real(disk));
    let device_of_root = fs::metadata(root).ok().map(|m| device(&m));
    let elsewhere = |meta: &fs::Metadata| device_of_root.is_some_and(|d| d != device(meta));
    let mut report = WalkReport::default();
    let mut visited = HashSet::from([real_root.clone(), real_start.clone()]);
    let mut batch = Vec::with_capacity(BATCH);
    let mut folders = vec![Folder { path: start.clone(), disk: disk.to_path_buf(), real: real_start }];
    let mut links: Vec<(VaultPath, PathBuf)> = Vec::new();
    loop {
        let Some(folder) = folders.pop() else {
            links.sort_by(|a, b| b.0.cmp(&a.0));
            let Some((path, link)) = links.pop() else { break };
            let (Ok(real), Ok(meta)) = (fs::canonicalize(&link), fs::metadata(&link)) else { continue };
            let info = EntryInfo {
                path: &path,
                folder: true,
                size: 0,
                outside_root: !real.starts_with(&real_root),
                other_device: elsewhere(&meta),
            };
            if policy.judge(&info) != Verdict::Skip && visited.insert(real.clone()) {
                push(&mut batch, sink, entry(&path, &link, &meta, Verdict::Index));
                folders.push(Folder { path, disk: link, real });
            }
            continue;
        };
        let outside = !folder.real.starts_with(&real_root);
        let children = match children(&folder.path, &folder.disk, &mut report) {
            Ok(children) => children,
            Err(e) => {
                report.unreadable.push((folder.path, e.kind()));
                continue;
            }
        };
        let mut inside = Vec::new();
        for (path, disk, kind) in children {
            if kind.is_symlink() && policy.sync.is_some() {
                continue;
            }
            let info =
                EntryInfo { path: &path, folder: kind.is_dir(), size: 0, outside_root: outside, other_device: false };
            if !kind.is_symlink() && policy.judge(&info) == Verdict::Skip {
                continue;
            }
            let Ok(meta) = fs::metadata(&disk) else { continue };
            if kind.is_symlink() && meta.is_dir() {
                report.links.push(path.clone());
                links.push((path, disk));
                continue;
            }
            if !(meta.is_dir() || meta.is_file()) {
                continue;
            }
            let leaves = kind.is_symlink() && !real(&disk).starts_with(&real_root);
            let verdict = policy.judge(&EntryInfo {
                size: meta.len(),
                outside_root: outside || leaves,
                other_device: elsewhere(&meta),
                ..info
            });
            if verdict == Verdict::Skip {
                continue;
            }
            if meta.is_dir() {
                let real = folder.real.join(disk.file_name().unwrap_or_default());
                if !visited.insert(real.clone()) {
                    continue;
                }
                inside.push(Folder { path: path.clone(), disk: disk.clone(), real });
            }
            push(&mut batch, sink, entry(&path, &disk, &meta, verdict));
        }
        folders.extend(inside.into_iter().rev());
    }
    if !batch.is_empty() {
        sink(batch);
    }
    report
}

pub(crate) fn children(
    folder: &VaultPath,
    dir: &Path,
    report: &mut WalkReport,
) -> io::Result<Vec<(VaultPath, PathBuf, fs::FileType)>> {
    let mut named = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry.and_then(|entry| Ok((entry.path(), entry.file_name(), entry.file_type()?)));
        let (disk, name, kind) = match entry {
            Ok(entry) => entry,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    report.partly.push(folder.clone());
                }
                continue;
            }
        };
        let path = name.to_str().filter(|name| !name.contains('\\')).and_then(|name| folder.join(name).ok());
        match path {
            Some(path) => named.push((path, !is_nfc(&name.to_string_lossy()), disk, kind)),
            None => report.unnamed.push(disk),
        }
    }
    named.sort_by(|a, b| (&a.0, a.1, &a.2).cmp(&(&b.0, b.1, &b.2)));
    let mut kept: Vec<(VaultPath, PathBuf, fs::FileType)> = Vec::with_capacity(named.len());
    for (path, _, disk, kind) in named {
        match kept.last() {
            Some((last, ..)) if *last == path => report.twins.push(disk),
            _ => kept.push((path, disk, kind)),
        }
    }
    Ok(kept)
}

pub fn locate(root: &Path, path: &VaultPath) -> PathBuf {
    let whole = root.join(path.as_str());
    let exists = |at: &Path| at.symlink_metadata().is_ok();
    let says_nothing = cfg!(target_os = "macos");
    if path.is_root() || path.as_str().is_ascii() || (exists(&whole) && !says_nothing) {
        return whole;
    }
    let mut at = root.to_path_buf();
    for part in path.as_str().split('/') {
        let next = at.join(part);
        at = if part.is_ascii() || (exists(&next) && !says_nothing) {
            next
        } else {
            let mut same: Vec<_> = fs::read_dir(&at)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_name().to_str().is_some_and(|name| name.nfc().eq(part.chars())))
                .map(|e| e.path())
                .collect();
            same.sort_by_key(|found| (*found != next, found.clone()));
            same.into_iter().next().unwrap_or(next)
        };
    }
    at
}

pub(crate) fn entry(path: &VaultPath, disk: &Path, meta: &fs::Metadata, verdict: Verdict) -> Entry {
    Entry {
        path: path.clone(),
        disk: disk.to_path_buf(),
        folder: meta.is_dir(),
        size: meta.len(),
        mtime_ns: meta.modified().map_or(0, nanoseconds),
        verdict,
    }
}

pub(crate) fn nanoseconds(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_nanos()).map_or(i64::MIN, |n| -n),
    }
}

fn push(batch: &mut Vec<Entry>, sink: &mut dyn FnMut(Vec<Entry>), entry: Entry) {
    batch.push(entry);
    if batch.len() == BATCH {
        sink(std::mem::replace(batch, Vec::with_capacity(BATCH)));
    }
}

pub(crate) fn device(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        std::os::unix::fs::MetadataExt::dev(meta)
    }
    #[cfg(not(unix))]
    {
        let _ = meta;
        0
    }
}
