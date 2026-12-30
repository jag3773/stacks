//! Publish a local document copy atomically, without replacing an occupied destination.

use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

/// Stage beside the destination, then link it into place. Unlike rename, a hard link
/// refuses an existing name (including a symlink), even if it appeared during the write.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish(path, bytes, |temp, path| fs::hard_link(temp, path))
}

/// `link` puts the staged file in place. A disk without hard links (exFAT, FAT: most USB keys) refuses every one: the
/// name is then taken by an empty file, which refuses an existing one all the same, and the staged one takes its place.
fn publish(path: &Path, bytes: &[u8], link: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().unwrap_or(Path::new("."));
    let (temp, mut file) = loop {
        let temp = dir.join(format!(".stacks-export-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match fs::File::create_new(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        match link(&temp, path) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => take(&temp, path),
            done => done,
        }
    })();
    let _ = fs::remove_file(temp);
    result
}

/// A kill in between leaves an empty file, never a part of a document that would pass for the whole.
fn take(temp: &Path, path: &Path) -> io::Result<()> {
    drop(fs::File::create_new(path)?);
    let put = fs::rename(temp, path);
    if put.is_err() {
        // This file is ours, just made.
        let _ = fs::remove_file(path);
    }
    put
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::TempDir;

    /// exFAT answers so to every hard link.
    #[test]
    fn a_disk_without_hard_links_gets_the_copy_too() {
        let dir = TempDir::new("export-no-links");
        let path = dir.join("copie.md");
        let none = |_: &Path, _: &Path| Err(io::Error::from(io::ErrorKind::Unsupported));
        publish(&path, b"texte", none).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"texte");
        assert_eq!(publish(&path, b"autre", none).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert!(publish(&dir.join("absent/copie.md"), b"", none).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"texte");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1, "nothing staged is left");
    }

    /// The name is taken empty, then gets the whole copy at once: a kill never leaves a part of it there.
    #[test]
    fn a_disk_without_hard_links_never_has_a_part_of_the_copy() {
        let dir = TempDir::new("export-whole");
        let path = dir.join("copie.md");
        let none = || Err(io::Error::from(io::ErrorKind::Unsupported));
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let staged = std::cell::Cell::new(0);
            let look = |temp: &Path, _: &Path| {
                staged.set(fs::metadata(temp)?.ino());
                none()
            };
            publish(&path, b"texte", look).unwrap();
            assert_eq!(fs::metadata(&path).unwrap().ino(), staged.get(), "the file written and synced beside it");
            fs::remove_file(&path).unwrap();
        }
        // The copy cannot be put there: the name taken for it is given back.
        let lost = |temp: &Path, _: &Path| fs::remove_file(temp).and_then(|()| none());
        assert!(publish(&path, b"texte", lost).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }

    #[test]
    fn copies_never_replace_an_occupied_name() {
        let dir = TempDir::new("export-test");
        let path = dir.join("copie été.md");
        save(&path, "é😀\nline".as_bytes()).unwrap();
        assert!(save(&path, b"replacement").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "é😀\nline");
        assert!(save(&dir, b"directory").is_err());
        assert!(save(&dir.join("missing/copy.txt"), b"").is_err());
        save(&dir.join("empty.txt"), b"").unwrap();
        // Two writers racing for the same name cannot both publish or mix their bytes.
        let race = dir.join("race.txt");
        let writers: Vec<_> = (0..8)
            .map(|i| {
                let path = race.clone();
                std::thread::spawn(move || save(&path, format!("writer {i}").as_bytes()).is_ok())
            })
            .collect();
        assert_eq!(writers.into_iter().filter_map(|w| w.join().unwrap().then_some(())).count(), 1);
        assert!(fs::read_to_string(race).unwrap().starts_with("writer "));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let locked = dir.join("locked");
            fs::create_dir(&locked).unwrap();
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();
            let denied = save(&locked.join("copy.txt"), b"denied");
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(denied.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
            let link = dir.join("link.txt");
            std::os::unix::fs::symlink(&path, &link).unwrap();
            assert!(save(&link, b"replacement").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), "é😀\nline");
        }
        assert!(
            fs::read_dir(&dir).unwrap().all(|p| !p
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".stacks-export-"))
        );
    }
}
