//! Renames drawn at random in small vaults where names, aliases and paths are easily taken for one another: every
//! link still leads to the file it led to.

// The tests play the other programs that write in a vault.
#![allow(clippy::disallowed_methods)]

mod common;

use std::collections::BTreeMap;

use common::{Draw, path, small};
use store::{Index, VaultPath};

const FOLDERS: [&str; 5] = ["", "a/", "b/", "a/c/", "Note/"];
const NAMES: [&str; 6] = ["Note.md", "Plan.md", "\u{c9}t\u{e9}.md", "Note.png", "v1.2.md", "c.md"];
const ALIASES: [&str; 4] = ["Note", "Plan", "Other", "c"];

fn file(draw: &mut Draw) -> String {
    format!("{}{}", draw.pick(&FOLDERS), draw.pick(&NAMES))
}

fn note(draw: &mut Draw) -> String {
    let mut text = match draw.below(3) {
        0 => format!("---\naliases: [{}]\n---\n", draw.pick(&ALIASES)),
        _ => String::new(),
    };
    for _ in 0..draw.below(4) {
        let whole = file(draw);
        let name = whole.rsplit('/').next().unwrap().to_string();
        let target = match draw.below(6) {
            0 => whole,
            1 => name,
            2 => whole.trim_end_matches(".md").to_string(),
            3 => name.trim_end_matches(".md").to_string(),
            4 => format!("../{name}"),
            _ => draw.pick(&ALIASES).to_string(),
        };
        text += &if draw.below(3) == 0 { format!("[x](<{target}>)\n") } else { format!("[[{target}|x]]\n") };
    }
    text
}

/// Where each link of each note leads, but for those that lead nowhere.
fn reached(index: &Index) -> BTreeMap<(String, usize), String> {
    let links = index.all_links().into_iter();
    links.filter_map(|l| Some(((l.from.to_string(), l.line), l.to?.to_string()))).collect()
}

/// Once `from`, a file or a folder, is called `to`.
fn moved(p: &str, from: &VaultPath, to: &VaultPath) -> String {
    if path(p).is_in(from) { format!("{to}{}", &p[from.as_str().len()..]) } else { p.to_string() }
}

#[test]
fn whatever_is_renamed_every_link_leads_where_it_did() {
    let mut draw = Draw(0x5eed);
    let mut followed = 0;
    for round in 0..120 {
        let files: BTreeMap<String, String> =
            (0..3 + draw.below(9)).map(|_| (file(&mut draw), note(&mut draw))).collect();
        let list: Vec<_> = files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let s = small("relink-any", &list);
        let mut index = s.index();
        for _ in 0..3 {
            let mut all: Vec<VaultPath> = index.notes().into_iter().map(|note| note.path).collect();
            all.extend(index.files().into_iter().map(|file| file.path));
            let from = if draw.below(4) == 0 { path(draw.pick(&["a", "b", "a/c"])) } else { draw.pick(&all).clone() };
            let name =
                if from.name().contains('.') { file(&mut draw) } else { draw.pick(&["d", "b/c", "Plan"]).to_string() };
            let to = path(&name);
            let ending = |p: &VaultPath| p.name().rsplit_once('.').map(|(_, end)| end.to_string());
            if ending(&to) != ending(&from) || !s.vault.exists(&from) || s.vault.exists(&to) || to.is_in(&from) {
                continue;
            }
            let before = reached(&index);
            let done = index.rename_and_relink(&from, &to).unwrap();
            assert!(done.failed.is_empty(), "{done:?}");
            let after = reached(&index);
            for ((note, line), file) in before {
                let (note, file) = (moved(&note, &from, &to), moved(&file, &from, &to));
                followed += 1;
                let is = after.get(&(note.clone(), line));
                assert_eq!(is, Some(&file), "round {round}: {from} to {to}, in {note} line {line}\n{files:#?}");
            }
        }
    }
    assert!(followed > 500, "{followed}");
}
