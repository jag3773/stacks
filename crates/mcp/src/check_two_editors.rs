use std::{
    collections::BTreeSet,
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use platform::scratch::TempDir;
use serde_json::json;

use super::{notes, vault::Vault};

const SAVES: usize = 400;

#[test]
fn what_another_program_saves_during_an_edit_is_kept() {
    let root = TempDir::new("mcp-two-editors");
    let path = root.join("Plan.md");
    fs::write(&path, "0\n\npassage\n").unwrap();
    let done = AtomicBool::new(false);
    let line = |path: &Path| fs::read_to_string(path).unwrap().lines().next().unwrap().to_string();
    let lost = std::thread::scope(|threads| {
        threads.spawn(|| {
            let mut vault = Vault::open(root.to_path_buf()).unwrap();
            for n in 0.. {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                match n % 3 {
                    0 => notes::append_to_note(&mut vault, &json!({"note": "Plan", "text": "more"})),
                    1 => notes::edit_note(
                        &mut vault,
                        &json!({"note": "Plan", "edits": [{"old": "passage", "new": "passage"}]}),
                    ),
                    _ => notes::add_comment(&mut vault, &json!({"note": "Plan", "passage": "passage", "comment": "c"})),
                };
            }
        });
        let lost: BTreeSet<usize> = (1..=SAVES)
            .filter(|n| {
                fs::write(root.join("other.tmp"), format!("{n}\n\npassage\n")).unwrap();
                fs::rename(root.join("other.tmp"), &path).unwrap();
                std::thread::sleep(Duration::from_micros(700));
                let end = Instant::now() + Duration::from_secs(3);
                while line(&path) != n.to_string() {
                    if Instant::now() > end {
                        return true;
                    }
                    std::thread::yield_now();
                }
                false
            })
            .take(3)
            .collect();
        done.store(true, Ordering::Relaxed);
        lost
    });
    assert!(lost.is_empty(), "lost: {lost:?}");
}
