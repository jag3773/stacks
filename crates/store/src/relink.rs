//! Renaming a file or a folder with the links that lead to it. Several files are written, so what is to be
//! done is noted first, beside the index: after a kill, `finish_renames` does the rest at the next launch.
//!
//! This module owns the `rename-<process>.json` files and `rename.lock`, beside `index.sqlite`.

mod merge;
mod target;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use logic::{
    markdown::{self, LinkStyle, Reference},
    path::VaultPath,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    error::StoreError,
    files::Expect,
    fs::running,
    index::{Index, LinkRow, Names, moved},
};

pub use merge::{Merged, Text};

/// What a rename did to the notes that link to the file.
#[derive(Debug, Default)]
pub struct Relinked {
    pub rewritten: Vec<VaultPath>,
    /// Notes whose links still have the old name, and why.
    pub failed: Vec<(VaultPath, StoreError)>,
}

/// A rename and the links to rewrite.
#[derive(Debug, PartialEq)]
struct Plan {
    from: VaultPath,
    to: VaultPath,
    notes: Vec<Rewrite>,
}

/// The links to change in one note, by what they are written with.
#[derive(Debug, PartialEq)]
struct Rewrite {
    /// Where the note is after the rename.
    note: VaultPath,
    /// The names in wikilinks, and those in Markdown links: the same one may change in two ways.
    targets: BTreeMap<String, String>,
    paths: BTreeMap<String, String>,
    /// Fingerprint of the text the rewrite was planned on.
    text: String,
}

impl Index {
    /// Renames a file or a folder (`Vault::rename`) and rewrites the links that would no longer reach the
    /// same file, in the text and in the properties. A link that still does, by an alias or by a name that
    /// did not change, stays as written. The index follows. The index must be up to date: links it does not
    /// know are not rewritten. A link keeps the way it is written: see `target`.
    pub fn rename_and_relink(&mut self, from: &VaultPath, to: &VaultPath) -> Result<Relinked, StoreError> {
        let mut plan = self.plan(from, to);
        if self.is_damaged() {
            // A damaged page reads as no link at all.
            self.refresh()?;
            plan = self.plan(from, to);
        }
        let journal = self.journal(std::process::id());
        // Whoever empties the system's cache takes the folder with it.
        journal.parent().map(fs::create_dir_all).transpose().map_err(|e| StoreError::Index(e.to_string()))?;
        platform::atomic::write(&journal, plan.to_json()).map_err(|e| StoreError::Index(e.to_string()))?;
        if let Err(e) = self.vault().rename(from, to) {
            fs::remove_file(&journal).ok();
            return Err(e);
        }
        let done = self.carry_out(&plan, drop);
        fs::remove_file(&journal).ok();
        self.follow(&plan, &done)?;
        Ok(done)
    }

    /// Ends the renames that a kill interrupted. For the launch, before the first refresh.
    pub fn finish_renames(&mut self) -> Result<Relinked, StoreError> {
        let mut all = Relinked::default();
        let dir = self.file().parent().map(PathBuf::from).unwrap_or_default();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let pid = name.strip_prefix("rename-").and_then(|n| n.strip_suffix(".json")).and_then(|n| n.parse().ok());
            // Another process may be at it right now.
            let Some(pid) = pid.filter(|pid| *pid == std::process::id() || !running(*pid)) else { continue };
            let plan = fs::read_to_string(self.journal(pid)).ok().and_then(|text| Plan::from_json(&text));
            // Killed before the rename itself: nothing happened.
            if let Some(plan) = plan.filter(|p| self.vault().exists(&p.to) && !self.still_there(p)) {
                let done = self.carry_out(&plan, drop);
                self.follow(&plan, &done)?;
                all.rewritten.extend(done.rewritten);
                all.failed.extend(done.failed);
            }
            fs::remove_file(entry.path()).ok();
        }
        Ok(all)
    }

    fn journal(&self, pid: u32) -> PathBuf {
        self.file().with_file_name(format!("rename-{pid}.json"))
    }

    /// The old name still exists, as another file than the new one.
    fn still_there(&self, plan: &Plan) -> bool {
        let (old, new) = (self.vault().absolute(&plan.from), self.vault().absolute(&plan.to));
        old.symlink_metadata().is_ok() && !crate::fs::same_file(&old, &new)
    }

    fn follow(&mut self, plan: &Plan, done: &Relinked) -> Result<(), StoreError> {
        let mut changed = vec![plan.from.clone(), plan.to.clone()];
        changed.extend(done.rewritten.iter().cloned());
        self.apply(&changed)
    }

    /// The links to rewrite: those of the notes that link to what moves, of the notes that move, and of the notes
    /// that name a file as the new one will be called, for it may stand in between.
    fn plan(&self, from: &VaultPath, to: &VaultPath) -> Plan {
        let mut plan = Plan { from: from.clone(), to: to.clone(), notes: Vec::new() };
        let Some((names, after)) = self.names_around(from, to) else { return plan };
        let arriving = after.keys_in(to);
        let leaving = names.keys_in(from);
        let mut linking: BTreeSet<VaultPath> = self.linking_in(from).into_iter().collect();
        for key in leaving.union(&arriving) {
            let arrives = arriving.contains(key);
            let touched = |link: &LinkRow| link.to.as_ref().is_some_and(|to| arrives || to.is_in(from));
            linking.extend(self.links_by_key(key).into_iter().filter(touched).map(|link| link.from));
        }
        for was in linking {
            // A note that cannot be read is tried again, and told, when its links are rewritten.
            let Ok(text) = self.vault().read_text(&was) else { continue };
            let rewrite = rewrite_of(&text, (&was, moved(&was, from, to)), (from, to), (&names, &after));
            plan.notes.extend(rewrite);
        }
        plan
    }

    /// Rewrites the notes of the plan, and gives `keep` each text. Doing it twice changes nothing more.
    fn carry_out(&self, plan: &Plan, mut keep: impl FnMut(Text)) -> Relinked {
        let mut done = Relinked::default();
        for rewrite in &plan.notes {
            match self.rewrite(rewrite) {
                Ok(Some(text)) => {
                    done.rewritten.push(rewrite.note.clone());
                    keep(text);
                }
                Ok(None) => {}
                Err(e) => done.failed.push((rewrite.note.clone(), e)),
            }
        }
        done
    }

    /// Rewrites the links of one note; `None` if there is nothing to change. A note written by somebody else
    /// in the meantime is read again.
    fn rewrite(&self, rewrite: &Rewrite) -> Result<Option<Text>, StoreError> {
        // A new name that is also an old one would be changed twice: only on the text of the plan.
        let chained =
            [&rewrite.targets, &rewrite.paths].iter().any(|map| map.values().any(|new| map.contains_key(new)));
        self.edit(&rewrite.note, |text| {
            (!chained || sum(text.as_bytes()) == rewrite.text).then(|| relinked(text, rewrite))
        })
    }

    /// Writes what `change` makes of the text of a note; `None` if it leaves it as it is. A note written by
    /// somebody else in the meantime is read again.
    fn edit(&self, note: &VaultPath, change: impl Fn(&str) -> Option<String>) -> Result<Option<Text>, StoreError> {
        let mut tries = 0;
        loop {
            let text = self.vault().read_text(note)?;
            let Some(new) = change(&text).filter(|new| *new != text) else { return Ok(None) };
            match self.vault().write_expecting(note, new.as_bytes(), Expect::Content(text.as_bytes())) {
                Err(StoreError::ChangedOnDisk(_)) if tries < 3 => tries += 1,
                other => return other.map(|_| Some(Text { note: note.clone(), was: text, now: new })),
            }
        }
    }
}

/// The links to write anew in the text of a note, `was` before and `note` after, once `from` is called `to`.
fn rewrite_of(
    text: &str,
    (was, note): (&VaultPath, VaultPath),
    (from, to): (&VaultPath, &VaultPath),
    (names, after): (&Names, &Names),
) -> Option<Rewrite> {
    let (mut targets, mut paths) = (BTreeMap::new(), BTreeMap::new());
    for link in markdown::read(text).references.iter().filter(|link| !link.target.is_empty()) {
        let Some(reached) = names.reach(&link.target, was) else { continue };
        let wanted = moved(&reached, from, to);
        let change = target::Change { was, note: &note, reached: &reached, wanted: &wanted };
        if let Some(new) = change.target(link, names, after) {
            let map = if link.style == LinkStyle::Wiki { &mut targets } else { &mut paths };
            map.insert(link.target.to_string(), new);
        }
    }
    let some = !targets.is_empty() || !paths.is_empty();
    some.then(|| Rewrite { note, targets, paths, text: sum(text.as_bytes()) })
}

/// The text with its links written anew: anchors, aliases, code and every other byte stay.
fn relinked(text: &str, rewrite: &Rewrite) -> String {
    let change = |link: &Reference| {
        let map = if link.style == LinkStyle::Wiki { &rewrite.targets } else { &rewrite.paths };
        let new = map.get(&*link.target)?;
        Some((new.clone(), link.anchor.as_ref().map(|anchor| anchor.to_string())))
    };
    markdown::rewrite(text, change).0
}

/// Waits until no other process renames in the vault whose index is at `index`, and keeps them waiting until the
/// file is dropped, or the process gone. Two renames at once would each miss what the other moves. To take before
/// the `refresh` that comes before a rename, and before the index itself: a wait must hold up nothing else. After
/// ten seconds, or without a file to lock, it goes on.
pub fn renaming_alone(index: &Path) -> Option<fs::File> {
    let lock = fs::File::options().create(true).append(true).open(index.with_file_name("rename.lock")).ok()?;
    for _ in 0..1000 {
        match lock.try_lock() {
            Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            Ok(()) => return Some(lock),
            Err(fs::TryLockError::Error(_)) => return None,
        }
    }
    None
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..16].iter().map(|b| format!("{b:02x}")).collect()
}

impl Plan {
    fn to_json(&self) -> String {
        let note =
            |n: &Rewrite| json!({"note": n.note.as_str(), "targets": n.targets, "paths": n.paths, "text": n.text});
        let notes: Vec<Value> = self.notes.iter().map(note).collect();
        json!({"from": self.from.as_str(), "to": self.to.as_str(), "notes": notes}).to_string()
    }

    /// `None` for a file that is not one of ours, whole.
    fn from_json(text: &str) -> Option<Plan> {
        let value: Value = serde_json::from_str(text).ok()?;
        let path = |value: &Value| VaultPath::new(value.as_str()?).ok();
        let note = |value: &Value| {
            let map = |value: &Value| -> Option<BTreeMap<String, String>> {
                value.as_object()?.iter().map(|(old, new)| Some((old.clone(), new.as_str()?.to_string()))).collect()
            };
            Some(Rewrite {
                note: path(&value["note"])?,
                targets: map(&value["targets"])?,
                // The plans of the first versions had none.
                paths: value.get("paths").map_or(Some(BTreeMap::new()), map)?,
                text: value["text"].as_str()?.to_string(),
            })
        };
        let notes = value["notes"].as_array()?.iter().map(note).collect::<Option<_>>()?;
        Some(Plan { from: path(&value["from"])?, to: path(&value["to"])?, notes })
    }
}
