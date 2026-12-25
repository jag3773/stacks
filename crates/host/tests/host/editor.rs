//! Another editor saves a note while the app writes it. It knows nothing of our locks.

use std::{
    io::{BufRead, BufReader},
    process::Stdio,
    time::{Duration, Instant},
};

use library::traits::{LibraryError, VaultAccess};

use super::{two_programs::start, *};

/// The app is killed while another editor saves: whatever the moment, the last save is there after the next launch.
#[test]
fn a_kill_while_another_editor_saves_loses_no_save() {
    let mut n = 0;
    for round in 0..60 {
        let d = disk(&[("a.md", "0\n")]);
        let mut child = start("edit", "a", &d, Stdio::piped());
        let mut line = String::new();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        while line != "ready\n" {
            line.clear();
            assert!(out.read_line(&mut line).unwrap() > 0, "the child did not start");
        }
        for _ in 0..20 + round {
            n += 1;
            fs::write(d.root.join("other.tmp"), format!("{n}\n")).unwrap();
            fs::rename(d.root.join("other.tmp"), d.root.join("a.md")).unwrap();
        }
        std::thread::sleep(Duration::from_micros(round * 7));
        child.kill().unwrap();
        child.wait().unwrap();
        store::clean::clean_up_older(&d.root, Duration::ZERO);
        let files = d.files();
        let there = files.values().any(|text| text.starts_with(format!("{n}\n").as_bytes()));
        assert!(there && !files.keys().any(|name| name.ends_with(".tmp")), "{n}: {files:?}");
    }
}

/// Another editor, which knows nothing of our locks, saves the note while the app edits it. After each of its
/// saves, the note is what it wrote, or what the app made of that.
#[test]
fn what_another_editor_saves_is_never_written_over() {
    let d = disk(&[("a.md", "0\n")]);
    let done = std::sync::atomic::AtomicBool::new(false);
    let lost = std::thread::scope(|threads| {
        threads.spawn(|| {
            let vault = d.vault();
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let was = vault.read(&path("a.md")).unwrap();
                let first = was.lines().next().unwrap();
                match vault.replace(&path("a.md"), was.as_bytes(), format!("{first}\nours\n").as_bytes()) {
                    Err(LibraryError::Changed(_)) => {}
                    done => done.unwrap(),
                }
            }
        });
        let save = |n: &u32| {
            let (note, staged) = (d.root.join("a.md"), d.root.join("other.tmp"));
            fs::write(&staged, format!("{n}\n")).unwrap();
            fs::rename(&staged, &note).unwrap();
            // What the app was writing meanwhile is written by then, or a little later on a busy machine. Nobody else
            // writes this number: a save that is lost never comes back.
            std::thread::sleep(Duration::from_micros(700));
            let end = Instant::now() + Duration::from_secs(20);
            let there = || fs::read_to_string(&note).unwrap().lines().next() == Some(&n.to_string());
            while !there() {
                if Instant::now() > end {
                    return true;
                }
                std::thread::yield_now();
            }
            false
        };
        let lost = (1..SAVES).find(save);
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        lost
    });
    assert_eq!(lost, None, "a save was lost");
}

const SAVES: u32 = 3000;
