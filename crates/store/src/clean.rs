//! Removes the files a killed process left beside the notes it was writing: `.stacks-<process>-<n>.tmp`,
//! the names `platform::atomic::staging` gives, and nothing else. One that holds what another program saved
//! (`swap`) is given back.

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
    swap::Held,
    walk::device,
};

/// Hidden folders of the vault the app writes in.
const OURS: [&str; 2] = [".trash", ".stacks"];

pub(crate) const AGE: Duration = Duration::from_secs(60);

/// Removes our staged files whose process is gone, wherever a scan of `root` goes, and says how many. One
/// younger than a minute stays: another computer that shares the folder may be writing it. To run at
/// launch, off the interface thread: it reads every folder.
pub fn clean_up(root: &Path) -> usize {
    clean_up_older(root, AGE)
}

/// `clean_up` with another age.
pub fn clean_up_older(root: &Path, age: Duration) -> usize {
    clean_up_on(root, age, |meta, _| device(meta))
}

/// `clean_up_older`, told which disk a folder is on: a test has only one.
fn clean_up_on(root: &Path, age: Duration, disk: impl Fn(&fs::Metadata, &VaultPath) -> u64) -> usize {
    let policy = ScanPolicy::for_root(root);
    let home = fs::metadata(root).ok().map(|meta| disk(&meta, &VaultPath::root()));
    let mut removed = 0;
    let mut folders = vec![(root.to_path_buf(), VaultPath::root())];
    while let Some((dir, folder)) = folders.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let (name, Ok(kind)) = (entry.file_name(), entry.file_type()) else { continue };
            let Some(name) = name.to_str() else { continue };
            // Links are not followed: what they lead to is cleaned where it is.
            if kind.is_dir() {
                let Ok(path) = folder.join(name) else { continue };
                let enters = |other_device: bool| match OURS.contains(&name) {
                    true => policy.cross_devices || !other_device,
                    false => {
                        let info = EntryInfo { path: &path, folder: true, size: 0, outside_root: false, other_device };
                        policy.judge(&info) == Verdict::Index
                    }
                };
                // The disk is asked only about a folder that may be gone into.
                let elsewhere =
                    || entry.metadata().is_ok_and(|meta| home.is_some_and(|home| home != disk(&meta, &path)));
                if enters(false) && enters(elsewhere()) {
                    folders.push((entry.path(), path));
                }
            } else if settle(&entry.path(), age) {
                removed += 1;
            }
        }
    }
    removed
}

/// `clean_up` for one folder outside the vault, such as that of a tablet: its own files, not its folders.
pub fn clean_folder(dir: &Path) {
    clean_folder_older(dir, AGE);
}

pub(crate) fn clean_folder_older(dir: &Path, age: Duration) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        settle(&entry.path(), age);
    }
}

/// Removes a file that one of our processes staged at least `age` ago and did not live to put in its place, and says
/// whether it did. What another program saved gets its name back.
pub(crate) fn settle(path: &Path, age: Duration) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else { return false };
    let held = Held::read(name);
    let process = held.as_ref().map(|held| held.process).or_else(|| staged_by(name));
    let old = |modified| SystemTime::now().duration_since(modified).is_ok_and(|gone| gone >= age);
    if process.is_none_or(running) || !path.symlink_metadata().is_ok_and(|m| !m.is_dir() && m.modified().is_ok_and(old))
    {
        return false;
    }
    match held {
        Some(held) => held.settle(path).unwrap_or(false),
        None => path.symlink_metadata().is_ok_and(|m| m.is_file()) && fs::remove_file(path).is_ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A home folder with another disk mounted in it: the scan does not go there, and neither does the cleaning.
    #[test]
    fn cleaning_a_home_folder_stays_on_its_disk() {
        let top = platform::scratch::TempDir::new("clean-disks");
        let _config = platform::config::isolate(&top.join("me"));
        // A home folder exists: one that does not is not known by its real path, which on a Mac is another.
        fs::create_dir_all(platform::config::home().unwrap()).unwrap();
        let staged = |folder: &str| {
            let dir = top.join(folder);
            fs::create_dir_all(&dir).unwrap();
            let file = dir.join(".stacks-3999999-1.tmp");
            fs::write(&file, "x").unwrap();
            file
        };
        let (here, nas, trash) = (staged("me/notes"), staged("nas/deep"), staged(".trash"));
        let disk = |_: &fs::Metadata, at: &VaultPath| u64::from(at.as_str() == "nas" || at.as_str() == ".trash");
        assert_eq!(clean_up_on(&top, Duration::ZERO, disk), 1);
        assert_eq!((here.exists(), nas.exists(), trash.exists()), (false, true, true));
        // All on one disk.
        assert_eq!(clean_up_older(&top, Duration::ZERO), 2);
        // A vault of notes goes wherever it leads.
        let vault = top.join("me/notes");
        let nas = staged("me/notes/nas");
        assert_eq!(clean_up_on(&vault, Duration::ZERO, disk), 1);
        assert!(!nas.exists());
    }
}
