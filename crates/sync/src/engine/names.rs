//! Names that stand in each other's way: a file and a folder of one name, letters that change, an old name to free
//! before the new one is taken.

use std::collections::{BTreeMap, HashSet};

use logic::{lang::tr, path::VaultPath};

use super::{
    Engine, Report,
    plan::Plan,
    settle::{Aside, agreed},
};
use crate::{
    error::SyncError,
    model::{Changes, Local, Row},
};

/// Names that will be free once the files that have them are gone.
pub(super) struct Freed(BTreeMap<String, usize>);

impl Freed {
    pub fn by<'a>(leaving: impl Iterator<Item = &'a VaultPath>) -> Freed {
        let mut keys = BTreeMap::new();
        for path in leaving {
            *keys.entry(path.fold_key()).or_default() += 1;
        }
        Freed(keys)
    }

    /// `path` may be refused until then: one has its name in other letters, is a file where it needs a folder, or is in
    /// a folder where it needs a file. `from`, the file to move there, is not in its own way.
    pub fn block(&self, path: &VaultPath, from: Option<&VaultPath>) -> bool {
        let key = path.fold_key();
        let own = usize::from(from.is_some_and(|from| from.fold_key() == key));
        let inside = format!("{key}/");
        self.0.get(&key).is_some_and(|files| *files > own)
            || key.match_indices('/').any(|(at, _)| self.0.contains_key(&key[..at]))
            || self.0.range(inside.clone()..).next().is_some_and(|(next, _)| next.starts_with(&inside))
    }
}

/// The outermost folder of a move that only changes its letters: its old name, and the new.
fn letters(from: &VaultPath, to: &VaultPath) -> Option<[VaultPath; 2]> {
    let (from, to) = (from.as_str(), to.as_str());
    let folders = from.match_indices('/').zip(to.match_indices('/'));
    let (old, new) = folders.map(|((a, _), (b, _))| (&from[..a], &to[..b])).find(|(old, new)| old != new)?;
    let (old, new) = (VaultPath::new(old).ok()?, VaultPath::new(new).ok()?);
    (old.fold_key() == new.fold_key()).then_some([old, new])
}

impl Engine {
    /// A file moved elsewhere, moved here.
    pub(super) fn follow(&mut self, from: &VaultPath, to: &VaultPath) -> Result<(), SyncError> {
        let (old, new) = (self.row(from), self.row(to));
        let Some(Local { hash, .. }) = old.local else { return Ok(()) };
        let look = self.doors.folder.rename(from, to, hash)?;
        let local = Some(Local::new(look, hash, self.doors.clock.now_ms()));
        let rows = vec![(from.clone(), agreed(Row { local: None, ..old })), (to.clone(), agreed(Row { local, ..new }))];
        self.commit(Changes { rows, ..Changes::default() })?;
        self.relettered = letters(from, to).filter(|[old, new]| self.followed(old, new));
        Ok(())
    }

    /// A folder took its new letters for all it holds: one of its other files tells.
    fn followed(&self, old: &VaultPath, new: &VaultPath) -> bool {
        // What is in a folder is between its name with `/` and its name with `0`, the next character.
        let Ok(end) = VaultPath::new(&format!("{old}0")) else { return false };
        let files = self.saved.rows.range(old.clone()..end).rev();
        let mut files = files.filter(|(path, row)| path.is_in(old) && row.local.is_some());
        files.find_map(|(path, _)| {
            let other = VaultPath::new(&format!("{new}{}", &path.as_str()[old.as_str().len()..])).ok()?;
            match (self.doors.folder.look(path), self.doors.folder.look(&other)) {
                (Ok(Some(_)), _) => Some(false),
                (Ok(None), Ok(Some(_))) => Some(true),
                _ => None,
            }
        }) == Some(true)
    }

    /// A file and a folder cannot have one name. The file gives way, on whichever device sees it first, and under a
    /// name all of them would choose.
    pub(super) fn find_ways(&self, plan: &mut Plan, aside: &Aside) {
        let leaving: HashSet<&VaultPath> = plan.trash.iter().chain(plan.rename.iter().map(|(from, _)| from)).collect();
        let busy: HashSet<&VaultPath> = plan.fetch.iter().chain(&plan.merge).chain(&plan.keep_both).collect();
        let sent: HashSet<&VaultPath> = plan.send.iter().collect();
        let (mut ways, mut wait) = (BTreeMap::new(), HashSet::new());
        for path in plan.fetch.iter().chain(plan.rename.iter().map(|(_, to)| to)) {
            // Files where this one needs folders.
            let mut at = path.parent();
            while !at.is_root() {
                let row = self.saved.rows.get(&at).filter(|row| row.local.is_some() && !aside.contains(&at));
                // One written in the middle of the last pass is still marked as left out, and is not if it is planned.
                let row = row.filter(|row| !row.left_out || busy.contains(&at) || sent.contains(&at));
                if row.is_some() && !leaving.contains(&at) {
                    wait.insert(path.clone());
                    // What changed elsewhere too is settled first, under its own name.
                    if !busy.contains(&at) {
                        ways.insert(at.clone(), ());
                    }
                }
                at = at.parent();
            }
            // A folder where this one needs a file.
            let under =
                self.saved.rows.range(path.clone()..).take_while(|(p, _)| p.as_str().starts_with(path.as_str()));
            let mut under = under.filter(|(p, row)| *p != path && p.is_in(path) && !row.left_out);
            if self.saved.rows[path].local.is_none() && under.any(|(p, row)| row.there().is_some() || sent.contains(p))
            {
                wait.insert(path.clone());
                ways.insert(path.clone(), ());
            }
        }
        plan.fetch.retain(|path| !wait.contains(path));
        plan.rename.retain(|(_, to)| !wait.contains(to));
        plan.send.retain(|path| !ways.contains_key(path));
        plan.give_way = ways.into_keys().collect();
    }

    /// Writes the file under the name of a conflict copy. It is sent next, and the deletion of the old name with it.
    pub(super) async fn give_way(&mut self, path: &VaultPath, report: &mut Report) -> Result<(), SyncError> {
        let row = self.row(path);
        let version = row.there().cloned();
        let (at, device) = match row.remote.as_ref().filter(|_| version.is_some()) {
            Some(remote) => (remote.at, remote.device),
            None => (self.doors.clock.now_ms(), self.identity.id),
        };
        let (day, name) = (self.doors.clock.day(at), self.device_name(&device));
        let content = row.local.map(|l| (l.hash, l.look.size)).or(version.as_ref().map(|v| (v.hash, v.size)));
        let Some(content) = content else { return Ok(()) };
        // Where the copy is refused, a device that syncs it gives way.
        let why = tr("is a folder elsewhere", "est un dossier ailleurs");
        let copy = self.synced_name(path, content, &day, &name, why)?;
        let copy = match (row.local, &version) {
            (Some(local), _) => {
                match self.doors.folder.look(&copy)? {
                    None => drop(self.doors.folder.rename(path, &copy, local.hash)?),
                    // Another device chose it first, and it came.
                    Some(_) => self.doors.folder.trash(path, local.hash)?,
                }
                self.look_again(&copy)?;
                Some(copy)
            }
            (None, Some(version)) => self.fetch_to(path, version, &day, &name).await?,
            (None, None) => return Ok(()),
        };
        let Some(copy) = copy else { return Ok(()) };
        report.conflicts.push(copy);
        self.commit_row(path, Row { local: None, agreed: version, left_out: false, ..row })
    }
}
