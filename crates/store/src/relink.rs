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

#[derive(Debug, Default)]
pub struct Relinked {
    pub rewritten: Vec<VaultPath>,
    pub failed: Vec<(VaultPath, StoreError)>,
}

#[derive(Debug, PartialEq)]
struct Plan {
    from: VaultPath,
    to: VaultPath,
    notes: Vec<Rewrite>,
}

#[derive(Debug, PartialEq)]
struct Rewrite {
    note: VaultPath,
    targets: BTreeMap<String, String>,
    paths: BTreeMap<String, String>,
    text: String,
}

impl Index {
    pub fn rename_and_relink(&mut self, from: &VaultPath, to: &VaultPath) -> Result<Relinked, StoreError> {
        let mut plan = self.plan(from, to);
        if self.is_damaged() {
            self.refresh()?;
            plan = self.plan(from, to);
        }
        let journal = self.journal(std::process::id());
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

    pub fn finish_renames(&mut self) -> Result<Relinked, StoreError> {
        let mut all = Relinked::default();
        let dir = self.file().parent().map(PathBuf::from).unwrap_or_default();
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let pid = name.strip_prefix("rename-").and_then(|n| n.strip_suffix(".json")).and_then(|n| n.parse().ok());
            let Some(pid) = pid.filter(|pid| *pid == std::process::id() || !running(*pid)) else { continue };
            let plan = fs::read_to_string(self.journal(pid)).ok().and_then(|text| Plan::from_json(&text));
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

    fn still_there(&self, plan: &Plan) -> bool {
        let (old, new) = (self.vault().absolute(&plan.from), self.vault().absolute(&plan.to));
        old.symlink_metadata().is_ok() && !crate::fs::same_file(&old, &new)
    }

    fn follow(&mut self, plan: &Plan, done: &Relinked) -> Result<(), StoreError> {
        let mut changed = vec![plan.from.clone(), plan.to.clone()];
        changed.extend(done.rewritten.iter().cloned());
        self.apply(&changed)
    }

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
            let Ok(text) = self.vault().read_text(&was) else { continue };
            let rewrite = rewrite_of(&text, (&was, moved(&was, from, to)), (from, to), (&names, &after));
            plan.notes.extend(rewrite);
        }
        plan
    }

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

    fn rewrite(&self, rewrite: &Rewrite) -> Result<Option<Text>, StoreError> {
        let chained =
            [&rewrite.targets, &rewrite.paths].iter().any(|map| map.values().any(|new| map.contains_key(new)));
        self.edit(&rewrite.note, |text| {
            (!chained || sum(text.as_bytes()) == rewrite.text).then(|| relinked(text, rewrite))
        })
    }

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

fn relinked(text: &str, rewrite: &Rewrite) -> String {
    let change = |link: &Reference| {
        let map = if link.style == LinkStyle::Wiki { &rewrite.targets } else { &rewrite.paths };
        let new = map.get(&*link.target)?;
        Some((new.clone(), link.anchor.as_ref().map(|anchor| anchor.to_string())))
    };
    markdown::rewrite(text, change).0
}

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
                paths: value.get("paths").map_or(Some(BTreeMap::new()), map)?,
                text: value["text"].as_str()?.to_string(),
            })
        };
        let notes = value["notes"].as_array()?.iter().map(note).collect::<Option<_>>()?;
        Some(Plan { from: path(&value["from"])?, to: path(&value["to"])?, notes })
    }
}
