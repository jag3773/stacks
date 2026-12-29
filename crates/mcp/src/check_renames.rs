//! What an agent renames or moves is still reached by the links to it, and nothing another program saves at that
//! moment is lost.

use std::{
    fs,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use platform::scratch::TempDir;
use serde_json::json;

use super::{notes, vault::Vault};

#[test]
fn links_by_path_follow_a_note_that_moves() {
    let root = TempDir::new("mcp-move");
    fs::create_dir_all(root.join("a/sub")).unwrap();
    fs::write(root.join("a/Plan.md"), "# Plan\n[near](sub/Near.md) ![p](pic.png)\n").unwrap();
    fs::write(root.join("a/pic.png"), "").unwrap();
    fs::write(root.join("a/sub/Near.md"), "x\n").unwrap();
    fs::write(root.join("a/Link.md"), "[[a/Plan]] [p](Plan.md) [[Plan]]\n").unwrap();
    let mut vault = Vault::open(root.to_path_buf()).unwrap();
    let out = notes::rename_note(&mut vault, &json!({"note": "Plan", "folder": "b"}));
    assert!(!out.is_error, "{}", out.structured);
    let read = |name: &str| fs::read_to_string(root.join(name)).unwrap();
    assert_eq!(read("a/Link.md"), "[[b/Plan]] [p](../b/Plan.md) [[Plan]]\n");
    assert_eq!(read("b/Plan.md"), "# Plan\n[near](../a/sub/Near.md) ![p](../a/pic.png)\n");
    assert_eq!((&out.structured["rewritten"], &out.structured["relink_errors"]), (&json!(2), &json!(0)));
}

/// Two notes have the old name: each link follows the note it means.
#[test]
fn a_link_follows_the_note_it_means() {
    let root = TempDir::new("mcp-same-name");
    fs::create_dir_all(root.join("Other")).unwrap();
    fs::write(root.join("Old.md"), "# Old\n").unwrap();
    fs::write(root.join("Other/Old.md"), "# Old\n").unwrap();
    fs::write(root.join("Link.md"), "[[Old]] [[Other/Old]]\n").unwrap();
    let mut vault = Vault::open(root.to_path_buf()).unwrap();
    notes::rename_note(&mut vault, &json!({"note": "Old.md", "name": "New"}));
    assert_eq!(fs::read_to_string(root.join("Link.md")).unwrap(), "[[New]] [[Other/Old]]\n");
}

#[test]
fn what_another_program_saves_during_a_rename_is_kept() {
    let root = TempDir::new("mcp-rename-race");
    fs::write(root.join("Plan.md"), "x\n").unwrap();
    let link = root.join("Link.md");
    fs::write(&link, "0\n[[Plan]]\n").unwrap();
    let done = AtomicBool::new(false);
    let (lost, renames) = std::thread::scope(|threads| {
        let agent = threads.spawn(|| {
            let mut vault = Vault::open(root.to_path_buf()).unwrap();
            let mut n = 0;
            while !done.load(Ordering::Relaxed) {
                let (from, to) = if n % 2 == 0 { ("Plan", "Goal") } else { ("Goal", "Plan") };
                notes::rename_note(&mut vault, &json!({"note": from, "name": to}));
                n += 1;
            }
            n
        });
        let mut lost = 0;
        for n in 1..=200 {
            // As the app: it saves only over what it has just read.
            loop {
                let now = fs::read_to_string(&link).unwrap();
                let rest = now.split_once('\n').unwrap().1;
                if store::vault::write_if(&link, Some(&now), &format!("{n}\n{rest}")).unwrap() {
                    break;
                }
            }
            // The line is never written by the agent: gone once is gone for good.
            std::thread::sleep(Duration::from_millis(15));
            lost += usize::from(!fs::read_to_string(&link).unwrap().starts_with(&format!("{n}\n")));
        }
        done.store(true, Ordering::Relaxed);
        (lost, agent.join().unwrap())
    });
    assert!(renames > 0);
    assert_eq!(lost, 0, "saves lost of 200, over {renames} renames");
}
