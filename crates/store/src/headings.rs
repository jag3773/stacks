//! Renaming a heading with the links that lead to it, `[[Note#Heading]]` and `![[Note#Heading]]`. Unlike a
//! renamed file nothing has moved, so a kill between two notes leaves links that name the old heading and
//! still open the note.

use std::collections::{BTreeMap, BTreeSet};

use logic::path::VaultPath;

use crate::{error::StoreError, files::Expect, index::Index, relink::Relinked};

impl Index {
    /// Heading `was` of `note` now reads `now`: the links of the other notes that reach it are rewritten, and
    /// the index follows. Only links that reach this very note count: another note of the same name keeps
    /// its own. The index must be up to date.
    pub fn follow_heading(&mut self, note: &VaultPath, was: &str, now: &str) -> Result<Relinked, StoreError> {
        let mut linking: BTreeMap<VaultPath, BTreeSet<String>> = BTreeMap::new();
        for link in self.backlinks(note) {
            if link.anchor.is_some_and(|anchor| anchor.trim().eq_ignore_ascii_case(was)) {
                linking.entry(link.from).or_default().insert(link.target);
            }
        }
        let mut done = Relinked::default();
        for (from, targets) in linking {
            match self.rename_heading_in(&from, &targets, was, now) {
                Ok(true) => done.rewritten.push(from),
                Ok(false) => {}
                Err(e) => done.failed.push((from, e)),
            }
        }
        self.apply(&done.rewritten)?;
        Ok(done)
    }

    /// False if there is nothing to change. A note written by somebody else in the meantime is read again.
    fn rename_heading_in(
        &self,
        note: &VaultPath,
        targets: &BTreeSet<String>,
        was: &str,
        now: &str,
    ) -> Result<bool, StoreError> {
        let mut tries = 0;
        loop {
            let (text, stamp) = self.vault().read_text_stamped(note)?;
            let new = targets
                .iter()
                .fold(text.clone(), |text, target| logic::embed::rename_heading(&text, target, was, now).0);
            if new == text {
                return Ok(false);
            }
            match self.vault().write_expecting(note, new.as_bytes(), Expect::Unchanged(stamp)) {
                Err(StoreError::ChangedOnDisk(_)) if tries < 3 => tries += 1,
                other => return other.map(|_| true),
            }
        }
    }
}
