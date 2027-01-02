#![allow(clippy::disallowed_methods)]

mod common;

use std::{
    fs,
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use common::{Draw, path};
use platform::scratch::TempDir;
use store::{Vault, clean::clean_up_older};

const CHILD: &str = "STACKS_KILL_CHILD";
const SIZE: usize = 2_000_000;

fn text(letter: u8) -> Vec<u8> {
    vec![letter; SIZE]
}

#[test]
fn kill_during_write_leaves_old_or_new() {
    if let Some(root) = std::env::var_os(CHILD) {
        let vault = Vault::open(root.as_ref()).unwrap();
        println!("\nwriting");
        for letter in b"ab".iter().cycle() {
            vault.write(&path("note.md"), &text(*letter)).unwrap();
        }
    }
    let root = TempDir::new("kill");
    let note = root.join("note.md");
    fs::write(&note, text(b'a')).unwrap();
    let mut draw = Draw(0x5eed);
    let (mut seen, mut left) = ([0, 0], 0);
    let vault = Vault::open(&root).unwrap();
    for round in 0..200 {
        let start = Instant::now();
        vault.write(&path("note.md"), &text(b'a')).unwrap();
        let some_writes = 4 * start.elapsed().as_micros() as usize;
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "kill_during_write_leaves_old_or_new", "--nocapture"])
            .env(CHILD, root.as_os_str())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        assert!(lines.any(|line| line.unwrap() == "writing"), "round {round}: the child writes");
        std::thread::sleep(Duration::from_micros(draw.below(some_writes) as u64));
        child.kill().unwrap();
        child.wait().unwrap();
        let now = fs::read(&note).unwrap();
        assert_eq!(now.len(), SIZE, "round {round}");
        assert!(now.iter().all(|b| *b == now[0]) && b"ab".contains(&now[0]), "round {round}: a mix");
        seen[usize::from(now[0] == b'b')] += 1;
        left += clean_up_older(&root, Duration::ZERO);
    }
    assert!(seen[0] > 0 && seen[1] > 0, "the kills came at different moments: {seen:?}");
    assert!(left > 0, "some came in the middle of a write");
    let names: Vec<_> = fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names, ["note.md"]);
}
