use std::{fs, io, io::Write, path::Path};

use platform::atomic::place;

use crate::fs::rename_once;

pub fn create_once(root: &Path, file: &Path, bytes: &[u8]) -> io::Result<bool> {
    let inside = file.parent().and_then(|dir| dir.strip_prefix(root).ok()).ok_or(io::ErrorKind::InvalidInput)?;
    let mut dir = root.to_path_buf();
    for part in inside {
        dir.push(part);
        match fs::create_dir(&dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            Ok(()) => platform::atomic::sync_dir(&dir),
            Err(_) => {}
        }
    }
    if file.symlink_metadata().is_ok() {
        return Ok(false);
    }
    place(
        file,
        |staged| staged.write_all(bytes),
        |staged, file| {
            let new = rename_once(staged, file)?;
            if !new {
                fs::remove_file(staged).ok();
            }
            Ok(new)
        },
    )
}

pub fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => {
            platform::atomic::sync_dir(file);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use platform::scratch::TempDir;

    use super::*;

    #[test]
    fn of_many_writers_of_one_name_one_wins_and_its_file_stays() {
        let root = TempDir::new("once");
        for n in 0..50 {
            let file = root.join(format!("log/{n}"));
            let won: Vec<usize> = std::thread::scope(|scope| {
                let all: Vec<_> = (0..8)
                    .map(|i| {
                        let (root, file) = (&root, &file);
                        scope.spawn(move || create_once(root, file, format!("{i}").as_bytes()).unwrap())
                    })
                    .collect();
                all.into_iter().enumerate().filter_map(|(i, t)| t.join().unwrap().then_some(i)).collect()
            });
            assert_eq!(won.len(), 1);
            assert_eq!(fs::read_to_string(&file).unwrap(), won[0].to_string());
        }
        assert_eq!(fs::read_dir(root.join("log")).unwrap().count(), 50, "nothing staged is left");
    }

    #[test]
    fn a_disk_that_is_not_there_is_not_made() {
        let root = TempDir::new("once-gone");
        let gone = root.join("usb");
        assert!(create_once(&gone, &gone.join("log/1"), b"x").is_err());
        assert!(!gone.exists());
        assert!(create_once(&root, &TempDir::new("once-out").join("x"), b"x").is_err());
        remove(&root.join("none")).unwrap();
    }
}
