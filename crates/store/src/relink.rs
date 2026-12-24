//! Renaming a file or a folder with the links that lead to it. Several files are written, so what is to be
//! done is noted first, beside the index: after a kill, `finish_renames` does the rest at the next launch.
//!
//! This module owns the `rename-<process>.json` files beside `index.sqlite`.

use std::{collections::BTreeMap, fs, path::PathBuf};

use logic::{markdown, path::VaultPath};
use platform::atomic::name_key;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    error::StoreError,
    files::Expect,
    fs::running,
    index::{Index, LinkRow, moved},
};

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
    /// `![](folder/name.png)` is renamed too, by its name.
    pictures: bool,
    notes: Vec<Rewrite>,
}

/// The links to change in one note, by what they are written with.
#[derive(Debug, PartialEq)]
struct Rewrite {
    /// Where the note is after the rename.
    note: VaultPath,
    targets: BTreeMap<String, String>,
    /// Fingerprint of the text the rewrite was planned on.
    text: String,
}

impl Index {
    /// Renames a file or a folder (`Vault::rename`) and rewrites the links that would no longer reach the
    /// same file, in the text and in the properties. A link that still does, by an alias or by a name that
    /// did not change, stays as written. The index follows. The index must be up to date: links it does not
    /// know are not rewritten.
    // ponytail: `![](folder/picture.png)` follows a new name, not a new folder, and only when no other file
    // has the same name.
    pub fn rename_and_relink(&mut self, from: &VaultPath, to: &VaultPath) -> Result<Relinked, StoreError> {
        let plan = self.plan(from, to);
        let journal = self.journal(std::process::id());
        platform::atomic::write(&journal, plan.to_json()).map_err(|e| StoreError::Index(e.to_string()))?;
        if let Err(e) = self.vault().rename(from, to) {
            fs::remove_file(&journal).ok();
            return Err(e);
        }
        let done = self.carry_out(&plan);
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
                let done = self.carry_out(&plan);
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

    /// The links to rewrite: those of the notes that link to what moves, and of the notes that move.
    fn plan(&self, from: &VaultPath, to: &VaultPath) -> Plan {
        let mut links: Vec<LinkRow> = self.all_links();
        let linking: std::collections::BTreeSet<VaultPath> = links
            .iter()
            .filter(|link| link.from.is_in(from) || link.to.as_ref().is_some_and(|to| to.is_in(from)))
            .map(|link| link.from.clone())
            .collect();
        links.retain(|link| linking.contains(&link.from) && !link.target.is_empty());
        let mut notes: BTreeMap<VaultPath, BTreeMap<String, String>> = BTreeMap::new();
        let pictures = self.only_picture(from, to);
        let Some(names) = self.names_after(from, to) else { return Plan::none(from, to) };
        for link in links {
            let Some(reached) = &link.to else { continue };
            let (note, wanted) = (moved(&link.from, from, to), moved(reached, from, to));
            let reaches = |text: &str| names.resolve(text, &note).as_ref() == Some(&wanted);
            if reaches(&link.target) {
                continue;
            }
            let with_extension = link.target.to_lowercase().ends_with(".md") || !wanted.is_note();
            let written = |p: &VaultPath, name: &str| match (with_extension, p.is_root()) {
                (true, true) => wanted.name().to_string(),
                (false, true) => name.to_string(),
                (true, false) => wanted.as_str().to_string(),
                (false, false) => format!("{p}/{name}"),
            };
            // A plain name stays one as long as it is enough to find the file.
            let plain = written(&VaultPath::root(), wanted.stem());
            let new = if !link.target.contains('/') && reaches(&plain) {
                plain
            } else {
                written(&wanted.parent(), wanted.stem())
            };
            notes.entry(note).or_default().insert(link.target, new);
        }
        let rewrite = |(note, targets): (VaultPath, _)| {
            let before = moved(&note, to, from);
            Rewrite { text: self.vault().read(&before).map(|text| sum(&text)).unwrap_or_default(), note, targets }
        };
        Plan { from: from.clone(), to: to.clone(), pictures, notes: notes.into_iter().map(rewrite).collect() }
    }

    /// `from` is a file, not a note, that gets another name, and no other file has the one it had.
    fn only_picture(&self, from: &VaultPath, to: &VaultPath) -> bool {
        let key = name_key(from.name());
        let same: Vec<_> = self.files().into_iter().filter(|f| name_key(f.path.name()) == key).collect();
        from.name() != to.name() && matches!(&same[..], [one] if one.path == *from)
    }

    /// Rewrites the notes of the plan. Doing it twice changes nothing more.
    fn carry_out(&self, plan: &Plan) -> Relinked {
        let mut done = Relinked::default();
        for rewrite in &plan.notes {
            match self.rewrite(rewrite, plan) {
                Ok(true) => done.rewritten.push(rewrite.note.clone()),
                Ok(false) => {}
                Err(e) => done.failed.push((rewrite.note.clone(), e)),
            }
        }
        done
    }

    /// Rewrites the links of one note; false if there is nothing to change. A note written by somebody else
    /// in the meantime is read again.
    fn rewrite(&self, rewrite: &Rewrite, plan: &Plan) -> Result<bool, StoreError> {
        let mut tries = 0;
        loop {
            let (text, stamp) = self.vault().read_text_stamped(&rewrite.note)?;
            // A new name that is also an old one would be changed twice: only on the text of the plan.
            let chained = rewrite.targets.values().any(|new| rewrite.targets.contains_key(new));
            if chained && sum(text.as_bytes()) != rewrite.text {
                return Ok(false);
            }
            let new = relinked(&text, &rewrite.targets, plan);
            if new == text {
                return Ok(false);
            }
            match self.vault().write_expecting(&rewrite.note, new.as_bytes(), Expect::Unchanged(stamp)) {
                Err(StoreError::ChangedOnDisk(_)) if tries < 3 => tries += 1,
                other => return other.map(|_| true),
            }
        }
    }
}

/// The text with its links written anew: anchors, aliases, code and every other byte stay.
fn relinked(text: &str, targets: &BTreeMap<String, String>, plan: &Plan) -> String {
    let (meta, body) = text.split_at(markdown::front_matter(text));
    let change = |part: &str, quoted: bool| {
        let (new, _) = markdown::rewrite_wikilinks(part, |link| {
            // In a table the bar before the alias is written `\|`: it is not part of the name.
            let target = link.target();
            let name = target.trim_end_matches('\\');
            let new = targets.get(name).filter(|new| !quoted || !new.contains(['"', '\'']))?;
            Some(link.with(&format!("{new}{}", &target[name.len()..]), link.anchor))
        });
        new
    };
    let out = change(meta, true) + &change(body, false);
    let pictures = plan.pictures.then(|| markdown::relink(&out, plan.from.name(), plan.to.name())).flatten();
    pictures.unwrap_or(out)
}

fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..16].iter().map(|b| format!("{b:02x}")).collect()
}

impl Plan {
    fn none(from: &VaultPath, to: &VaultPath) -> Plan {
        Plan { from: from.clone(), to: to.clone(), pictures: false, notes: Vec::new() }
    }

    fn to_json(&self) -> String {
        let notes: Vec<Value> =
            self.notes.iter().map(|n| json!({"note": n.note.as_str(), "targets": n.targets, "text": n.text})).collect();
        json!({"from": self.from.as_str(), "to": self.to.as_str(), "pictures": self.pictures, "notes": notes})
            .to_string()
    }

    /// `None` for a file that is not one of ours, whole.
    fn from_json(text: &str) -> Option<Plan> {
        let value: Value = serde_json::from_str(text).ok()?;
        let path = |value: &Value| VaultPath::new(value.as_str()?).ok();
        let note = |value: &Value| {
            let targets = value["targets"].as_object()?;
            let targets = targets.iter().map(|(old, new)| Some((old.clone(), new.as_str()?.to_string())));
            Some(Rewrite {
                note: path(&value["note"])?,
                targets: targets.collect::<Option<_>>()?,
                text: value["text"].as_str()?.to_string(),
            })
        };
        let notes = value["notes"].as_array()?.iter().map(note).collect::<Option<_>>()?;
        let pictures = value["pictures"].as_bool()?;
        Some(Plan { from: path(&value["from"])?, to: path(&value["to"])?, pictures, notes })
    }
}
