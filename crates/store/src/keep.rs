use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use logic::lang::tr;
use platform::atomic::place;
use sha2::{Digest, Sha256};

use crate::{
    fs::{alone, rename_new},
    swap::replace_if,
};

const TRIES: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen(Option<[u8; 32]>);

impl Seen {
    pub fn new(content: &[u8]) -> Seen {
        Seen(Some(Sha256::digest(content).into()))
    }

    fn of(path: &Path) -> io::Result<Seen> {
        let mut file = match fs::File::open(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Seen(None)),
            file => file?,
        };
        let (mut sum, mut piece) = (Sha256::new(), vec![0; 1 << 16]);
        loop {
            match file.read(&mut piece) {
                Ok(0) => return Ok(Seen(Some(sum.finalize().into()))),
                Ok(n) => sum.update(&piece[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

pub fn write<E: From<io::Error>>(
    path: &Path,
    mut seen: Seen,
    beside: impl Fn() -> PathBuf,
    kept: &mut Vec<PathBuf>,
    fill: impl Fn(&mut fs::File) -> Result<(), E>,
) -> Result<Seen, E> {
    for _ in 0..TRIES {
        let done = place(path, &fill, |staged, real| {
            let _alone = alone(real);
            let ours = Seen::of(staged)?;
            let placed = match seen {
                Seen(Some(_)) => replace_if(staged, real, |file| Seen::of(file).is_ok_and(|now| now == seen))?,
                Seen(None) => match rename_new(staged, real) {
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => false,
                    done => done.map(|()| true)?,
                },
            };
            if !placed {
                fs::remove_file(staged).ok();
            }
            Ok::<_, E>(placed.then_some(ours))
        })?;
        if let Some(ours) = done {
            return Ok(ours);
        }
        seen = match fs::read(path) {
            Ok(theirs) => {
                kept.push(put_aside(&theirs, &beside)?);
                Seen::new(&theirs)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Seen(None),
            Err(e) => return Err(e.into()),
        };
    }
    let why = tr("it keeps changing on the disk", "le fichier change sans cesse sur le disque");
    Err(io::Error::other(why).into())
}

fn put_aside(content: &[u8], beside: &impl Fn() -> PathBuf) -> io::Result<PathBuf> {
    loop {
        let to = beside();
        let fill = |file: &mut fs::File| io::Write::write_all(file, content);
        match place(&to, fill, rename_new) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| to),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        time::{Duration, Instant},
    };

    use platform::{atomic::free_path, scratch::TempDir};

    use super::*;

    fn save(path: &Path, seen: Seen, text: &str) -> io::Result<(Seen, Vec<PathBuf>)> {
        let mut kept = Vec::new();
        let beside = || free_path(path.parent().unwrap(), "theirs", "csv");
        let fill = |file: &mut fs::File| io::Write::write_all(file, text.as_bytes());
        write(path, seen, beside, &mut kept, fill).map(|seen| (seen, kept))
    }

    #[test]
    fn what_was_not_seen_is_kept_beside() {
        let root = TempDir::new("keep");
        let path = root.join("a.csv");
        let read = |path: &Path| fs::read_to_string(path).unwrap();
        let (seen, kept) = save(&path, Seen::default(), "one").unwrap();
        assert!(kept.is_empty() && seen == Seen::new(b"one"));
        let (seen, kept) = save(&path, seen, "two").unwrap();
        assert!(kept.is_empty() && read(&path) == "two");
        fs::write(&path, "new").unwrap();
        let (seen, kept) = save(&path, seen, "three").unwrap();
        assert_eq!((read(&path), read(&kept[0]), kept.len()), ("three".into(), "new".into(), 1));
        fs::remove_file(&path).unwrap();
        assert!(save(&path, seen, "four").unwrap().1.is_empty() && read(&path) == "four");
        let (_, kept) = save(&path, Seen::default(), "five").unwrap();
        assert_eq!((read(&path), read(&kept[0])), ("five".into(), "four".into()));
        assert_eq!(fs::read_dir(&*root).unwrap().count(), 3, "nothing staged is left");
    }

    #[test]
    fn nothing_is_written_when_the_other_version_cannot_be_kept() {
        let root = TempDir::new("keep-fails");
        let path = root.join("a.csv");
        fs::write(&path, "theirs").unwrap();
        let fill = |file: &mut fs::File| io::Write::write_all(file, b"ours");
        let nowhere = || root.join("missing/b.csv");
        assert!(write(&path, Seen::new(b"old"), nowhere, &mut Vec::new(), fill).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn a_program_that_never_stops_saving_loses_nothing() {
        const SAVES: usize = 200;
        let root = TempDir::new("keep-race");
        let path = root.join("a.csv");
        fs::write(&path, "0").unwrap();
        let done = AtomicBool::new(false);
        let long = |line: &str| format!("{line}\n{}", "x".repeat(1 << 18));
        let holds = |path: &Path, text: &str| {
            let mut start = vec![0; text.len() + 1];
            let read = fs::File::open(path).and_then(|mut file| file.read_exact(&mut start));
            read.is_ok() && start == format!("{text}\n").as_bytes()
        };
        let kept = |text: &str| {
            let copies = fs::read_dir(&*root).unwrap().flatten().map(|e| e.path());
            let mut copies = copies.filter(|p| p.extension().is_some_and(|e| e == "csv"));
            holds(&path, text) || copies.any(|copy| holds(&copy, text))
        };
        let lost = std::thread::scope(|threads| {
            let other = threads.spawn(|| {
                let lost = (1..=SAVES).find(|n| {
                    let text = format!("their {n}");
                    fs::write(root.join("other"), long(&text)).unwrap();
                    fs::rename(root.join("other"), &path).unwrap();
                    std::thread::sleep(Duration::from_micros(*n as u64 * 733 % 9000));
                    let end = Instant::now() + Duration::from_secs(5);
                    while !kept(&text) {
                        if Instant::now() > end {
                            return true;
                        }
                        std::thread::yield_now();
                    }
                    false
                });
                done.store(true, Ordering::Relaxed);
                lost
            });
            let mut seen = Seen::new(b"0");
            for n in 0.. {
                if let Ok((now, _)) = save(&path, seen, &long(&format!("our {n}"))) {
                    seen = now;
                }
                if done.load(Ordering::Relaxed) {
                    break;
                }
            }
            other.join().unwrap()
        });
        assert_eq!(lost, None, "this save was lost");
    }
}
