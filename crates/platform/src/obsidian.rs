use std::{fs, path::Path};

use logic::obsidian::Habits;

const MOST: u64 = 1_000_000;

pub fn habits(root: &Path) -> Habits {
    let read = |name: &str| {
        let path = root.join(".obsidian").join(name);
        let plain = fs::metadata(&path).is_ok_and(|file| file.is_file() && file.len() <= MOST);
        plain.then(|| fs::read_to_string(&path).ok()).flatten().unwrap_or_default()
    };
    Habits::read(&read("app.json"), &read("daily-notes.json"), &read("templates.json"))
}
