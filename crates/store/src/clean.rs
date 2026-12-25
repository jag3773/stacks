//! Removes the files a killed process left beside the notes it was writing: `.stacks-<process>-<n>.tmp`,
//! the names `platform::atomic::staging` gives, and nothing else.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

use logic::path::VaultPath;
use platform::atomic::staged_by;

use crate::{
    fs::running,
    policy::{EntryInfo, ScanPolicy, Verdict},
};

/// Hidden folders of the vault the app writes in.
const OURS: [&str; 2] = [".trash", ".stacks"];

const AGE: Duration = Duration::from_secs(60);

/// Removes our staged files whose process is gone, wherever a scan of `root` goes, and says how many. One
/// younger than a minute stays: another computer that shares the folder may be writing it. To run at
/// launch, off the interface thread: it reads every folder.
pub fn clean_up(root: &Path) -> usize {
    clean_up_older(root, AGE)
}

/// `clean_up` with another age.
pub fn clean_up_older(root: &Path, age: Duration) -> usize {
    let policy = ScanPolicy::for_root(root);
    let mut removed = 0;
    let mut folders = vec![(root.to_path_buf(), VaultPath::root())];
    while let Some((dir, folder)) = folders.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (name, Ok(kind)) = (entry.file_name(), entry.file_type()) else { continue };
            let Some(name) = name.to_str() else { continue };
            // Links are not followed: what they lead to is cleaned where it is.
            if kind.is_dir() {
                let Ok(path) = folder.join(name) else { continue };
                let info = EntryInfo { path: &path, folder: true, size: 0, outside_root: false, other_device: false };
                if OURS.contains(&name) || policy.judge(&info) == Verdict::Index {
                    folders.push((entry.path(), path));
                }
            } else if is_left(&entry, age) && fs::remove_file(entry.path()).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

/// `clean_up` for one folder outside the vault, such as that of a tablet: its own files, not its folders.
pub fn clean_folder(dir: &Path) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten().filter(|entry| is_left(entry, AGE)) {
        fs::remove_file(entry.path()).ok();
    }
}

/// A file one of our processes staged at least `age` ago, and did not live to put in its place.
fn is_left(entry: &fs::DirEntry, age: Duration) -> bool {
    let staged = entry.file_name().to_str().and_then(staged_by).is_some_and(|pid| !running(pid));
    let old = |modified| SystemTime::now().duration_since(modified).is_ok_and(|gone| gone >= age);
    staged && entry.metadata().is_ok_and(|m| m.is_file() && m.modified().is_ok_and(old))
}
