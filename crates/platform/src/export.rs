use std::{
    fs,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    publish(path, bytes, |temp, path| fs::hard_link(temp, path))
}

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

fn take(temp: &Path, path: &Path) -> io::Result<()> {
    drop(fs::File::create_new(path)?);
    let put = fs::rename(temp, path);
    if put.is_err() {
        let _ = fs::remove_file(path);
    }
    put
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::TempDir;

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
