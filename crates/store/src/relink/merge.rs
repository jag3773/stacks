use std::{collections::BTreeSet, fs};

use logic::{markdown, path::VaultPath};

use super::{Plan, Relinked, relinked, rewrite_of};
use crate::{error::StoreError, index::Index};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub note: VaultPath,
    pub was: String,
    pub now: String,
}

#[derive(Debug)]
pub struct Merged {
    pub from: VaultPath,
    pub into: VaultPath,
    pub trashed: VaultPath,
    pub texts: Vec<Text>,
    pub failed: Vec<(VaultPath, StoreError)>,
}

impl Index {
    pub fn merge_note(&mut self, from: &VaultPath, into: &VaultPath) -> Result<Merged, StoreError> {
        if from == into || !into.is_note() {
            return Err(StoreError::NotAFile(into.clone()));
        }
        let own = self.vault().read_text(from)?;
        if self.is_damaged() {
            self.refresh()?;
        }
        let (plan, body) = self.plan_merge(from, into, &own)?;
        let journal = self.journal(std::process::id());
        journal.parent().map(fs::create_dir_all).transpose().map_err(|e| StoreError::Index(e.to_string()))?;
        platform::atomic::write(&journal, plan.to_json()).map_err(|e| StoreError::Index(e.to_string()))?;
        let mut texts = Vec::new();
        let moved = self.edit(into, |text| Some(joined(text, &body))).and_then(|text| {
            texts.extend(text);
            self.vault().trash_as_read(from, own.as_bytes())
        });
        let trashed = match moved {
            Ok(trashed) => trashed,
            Err(e) => {
                fs::remove_file(&journal).ok();
                for text in texts {
                    self.edit(into, |now| (now == text.now).then(|| text.was.clone())).ok();
                }
                return Err(e);
            }
        };
        let done = self.carry_out(&plan, |text| match texts.iter_mut().find(|known| known.note == text.note) {
            Some(known) if known.now == text.was => known.now = text.now,
            _ => texts.push(text),
        });
        fs::remove_file(&journal).ok();
        self.follow(&plan, &done)?;
        Ok(Merged { from: from.clone(), into: into.clone(), trashed, texts, failed: done.failed })
    }

    pub fn undo_merge(&mut self, merged: &Merged) -> Result<Relinked, StoreError> {
        let vault = self.vault();
        let (gone, back) = (vault.absolute(&merged.trashed), vault.absolute(&merged.from));
        back.parent().map(fs::create_dir_all).transpose().map_err(|e| StoreError::from_io(&merged.from, e))?;
        crate::vault::rename(&gone, &back).map_err(|e| StoreError::from_io(&merged.from, e))?;
        let mut done = Relinked::default();
        for text in merged.texts.iter().rev() {
            match self.edit(&text.note, |now| (now == text.now).then(|| text.was.clone())) {
                Ok(Some(_)) => done.rewritten.push(text.note.clone()),
                Ok(None) => done.failed.push((text.note.clone(), StoreError::ChangedOnDisk(text.note.clone()))),
                Err(e) => done.failed.push((text.note.clone(), e)),
            }
        }
        let mut changed = done.rewritten.clone();
        changed.push(merged.from.clone());
        self.apply(&changed)?;
        Ok(done)
    }

    fn plan_merge(&self, from: &VaultPath, into: &VaultPath, text: &str) -> Result<(Plan, String), StoreError> {
        let mut plan = Plan { from: from.clone(), to: into.clone(), notes: Vec::new() };
        let Some((names, after)) = self.names_without(from) else {
            return Err(StoreError::Index("names".to_string()));
        };
        let linking: BTreeSet<VaultPath> =
            self.backlinks(from).into_iter().map(|link| link.from).filter(|note| note != from).collect();
        for was in linking {
            let Ok(text) = self.vault().read_text(&was) else { continue };
            plan.notes.extend(rewrite_of(&text, (&was, was.clone()), (from, into), (&names, &after)));
        }
        let own = rewrite_of(text, (from, into.clone()), (from, into), (&names, &after));
        let text = own.map_or_else(|| text.to_string(), |own| relinked(text, &own));
        let body = text[markdown::front_matter(&text)..].trim_matches(['\r', '\n']).to_string();
        Ok((plan, body))
    }
}

fn joined(text: &str, body: &str) -> String {
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let body = body.replace("\r\n", "\n").replace('\n', end);
    let text = text.trim_end_matches(['\r', '\n']);
    match (text.is_empty(), body.is_empty()) {
        (_, true) => format!("{text}{end}"),
        (true, _) => format!("{body}{end}"),
        _ => format!("{text}{end}{end}{body}{end}"),
    }
}
