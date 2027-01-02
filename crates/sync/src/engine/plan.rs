use std::collections::{BTreeSet, HashMap, HashSet};

use logic::{
    path::VaultPath,
    sync::{
        filter::{Rules, Verdict},
        reconcile::{Action, Known, decide},
    },
};

use super::{
    Engine, Report,
    large::{HELD, Large},
    refused::may_be_moved,
};
use crate::{
    error::{FolderError, SyncError},
    model::{Changes, Hash, Row},
};

const FEW: usize = 20;

#[derive(Debug, Default)]
pub(super) struct Plan {
    pub agree: Vec<VaultPath>,
    pub rename: Vec<(VaultPath, VaultPath)>,
    pub fetch: Vec<VaultPath>,
    pub merge: Vec<VaultPath>,
    pub keep_both: Vec<VaultPath>,
    pub trash: Vec<VaultPath>,
    pub send: Vec<VaultPath>,
    pub send_deletion: Vec<VaultPath>,
    pub give_way: Vec<VaultPath>,
    pub large: Vec<(VaultPath, Large)>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        let Plan { agree, rename, fetch, merge, keep_both, trash, send, send_deletion, give_way, large } = self;
        let all = [agree, fetch, merge, keep_both, trash, send, send_deletion, give_way];
        rename.is_empty() && large.is_empty() && all.iter().all(|paths| paths.is_empty())
    }
}

impl Engine {
    pub(super) fn plan(
        &mut self,
        aside: &mut BTreeSet<VaultPath>,
        sure: bool,
        report: &mut Report,
    ) -> Result<Plan, SyncError> {
        let mut plan = Plan::default();
        let mut changes = Changes::default();
        let mut refused = Vec::new();
        for (path, row) in &self.saved.rows {
            if aside.contains(path) || at_rest(row) {
                if row.local.is_none() && row.there().is_some() {
                    refused.push(path.clone());
                }
                continue;
            }
            if left_out(&self.rules, path, row) {
                leave(&mut changes, path, row);
                continue;
            }
            let hidden = match row.local.is_none() {
                true => self.doors.folder.look(path),
                false => Ok(None),
            };
            let hidden = match hidden {
                Ok(look) => look,
                Err(FolderError::Gone) => return Err(FolderError::Gone.into()),
                Err(e) => {
                    aside.insert(path.clone());
                    refused.push(path.clone());
                    if row.there().is_some() || row.agreed.is_some() {
                        report.problem(path, &e);
                    }
                    continue;
                }
            };
            let mut way = None;
            if let Some(look) = hidden {
                let known = row.agreed.is_some() || row.left_out;
                if known || matches!(self.rules.judge(path, look.size), Verdict::LeftOut(_)) {
                    leave(&mut changes, path, row);
                    continue;
                }
                match self.doors.folder.open(path) {
                    Err(e @ FolderError::Taken(_)) => way = Some(e),
                    _ => {
                        aside.insert(path.clone());
                        refused.push(path.clone());
                        report.again.push(path.clone());
                        continue;
                    }
                }
            }
            if let Some(e) = way.filter(|_| row.there().is_some()) {
                aside.insert(path.clone());
                refused.push(path.clone());
                report.problem(path, &e);
                continue;
            }
            let list = match decide(&known(row)) {
                Action::Agree => &mut plan.agree,
                Action::Fetch => &mut plan.fetch,
                Action::Trash => &mut plan.trash,
                Action::Send => &mut plan.send,
                Action::SendDeletion => &mut plan.send_deletion,
                Action::Merge => &mut plan.merge,
                Action::KeepBoth => &mut plan.keep_both,
            };
            list.push(path.clone());
        }
        self.commit(changes)?;
        self.pair_renames(&mut plan, &refused, aside);
        self.find_ways(&mut plan, aside);
        let large = |path: &VaultPath| self.saved.rows[path].there().is_some_and(|v| v.size > HELD);
        for (list, what) in [(&mut plan.fetch, Large::Fetch), (&mut plan.merge, Large::Merge)] {
            plan.large.extend(list.extract_if(.., |path| large(path)).map(|path| (path, what)));
        }
        let to_receive = |path: &VaultPath| self.saved.rows[path].local.is_none() && large(path);
        let ways = plan.give_way.extract_if(.., |path| to_receive(path));
        plan.large.extend(ways.map(|path| (path, Large::GiveWay)));
        self.sure.retain(|path| plan.send_deletion.contains(path));
        let missing = if sure { BTreeSet::new() } else { self.missing(&plan) };
        let lost = missing.len();
        let counts = |path: &VaultPath, row: &Row| row.agreed.is_some() && !row.left_out && !self.sure.contains(path);
        let agreed = self.saved.rows.iter().filter(|(path, row)| counts(path, row)).count();
        let empty = !self.saved.rows.values().any(|row| row.local.is_some() && !row.left_out);
        if lost > FEW.max(agreed / 2) || empty && lost > 0 {
            self.missing = missing;
            return Err(SyncError::ManyDeletions(lost));
        }
        Ok(plan)
    }

    pub fn confirm_missing(&mut self) {
        self.sure.append(&mut self.missing);
    }

    pub fn leave_out(&mut self, rules: &Rules) -> Result<(), SyncError> {
        let mut changes = Changes::default();
        for (path, row) in &self.saved.rows {
            if left_out(rules, path, row) {
                leave(&mut changes, path, row);
            }
        }
        if changes.rows.is_empty() { Ok(()) } else { self.commit(changes) }
    }

    fn pair_renames(&self, plan: &mut Plan, refused: &[VaultPath], aside: &mut BTreeSet<VaultPath>) {
        let mut from: HashMap<Hash, Vec<VaultPath>> = HashMap::new();
        for path in &plan.trash {
            if let Some(local) = self.saved.rows[path].local {
                from.entry(local.hash).or_default().push(path.clone());
            }
        }
        if from.is_empty() {
            return;
        }
        plan.fetch.retain(|to| {
            let row = &self.saved.rows[to];
            let hash = row.there().filter(|_| row.local.is_none()).map(|v| v.hash);
            match hash.and_then(|h| from.get_mut(&h)?.pop()) {
                Some(path) => plan.rename.push((path, to.clone())),
                None => return true,
            }
            false
        });
        for to in refused {
            let to = &self.saved.rows[to];
            let Some(from) = to.there().and_then(|v| from.get_mut(&v.hash)) else { continue };
            let moved = from.iter().position(|path| may_be_moved(&self.saved.rows[path], to));
            aside.extend(moved.map(|at| from.swap_remove(at)));
        }
        let moved: HashSet<&VaultPath> = plan.rename.iter().map(|(from, _)| from).collect();
        plan.trash.retain(|path| !moved.contains(path) && !aside.contains(path));
    }

    fn missing(&self, plan: &Plan) -> BTreeSet<VaultPath> {
        let mut arrived: HashMap<Hash, usize> = HashMap::new();
        for hash in plan.send.iter().filter_map(|path| Some(self.saved.rows[path].local?.hash)) {
            *arrived.entry(hash).or_default() += 1;
        }
        let mut moved = |path: &VaultPath| {
            let left = self.saved.rows[path].agreed.as_ref().and_then(|version| arrived.get_mut(&version.hash));
            left.filter(|left| **left > 0).map(|left| *left -= 1).is_some()
        };
        let lost: Vec<&VaultPath> = plan.send_deletion.iter().rev().filter(|path| !moved(path)).collect();
        lost.into_iter().filter(|path| !self.sure.contains(*path)).cloned().collect()
    }
}

fn left_out(rules: &Rules, path: &VaultPath, row: &Row) -> bool {
    let out = |size| matches!(rules.judge(path, size), Verdict::LeftOut(_));
    match (row.local, row.there()) {
        (None, None) => out(0),
        (local, there) => local.is_some_and(|l| out(l.look.size)) || there.is_some_and(|v| out(v.size)),
    }
}

fn at_rest(row: &Row) -> bool {
    let (local, agreed, there) = (row.local.map(|l| l.hash), row.agreed.as_ref(), row.there());
    !row.left_out
        && local == there.map(|v| v.hash)
        && local == agreed.map(|v| v.hash)
        && (local.is_some() || row.buried || row.remote.is_none())
}

fn known(row: &Row) -> Known<Hash> {
    let remote = row.there().map(|v| v.hash);
    let trusted = row.local.is_some() && remote.is_some() || !row.left_out;
    Known {
        local: row.local.map(|l| l.hash),
        agreed: row.agreed.as_ref().filter(|_| trusted).map(|v| v.hash),
        remote,
        buried: row.remote.as_ref().and_then(|r| r.was).filter(|_| !row.buried && !row.left_out),
    }
}

fn leave(changes: &mut Changes, path: &VaultPath, row: &Row) {
    if !row.left_out {
        changes.rows.push((path.clone(), Row { left_out: true, ..row.clone() }));
    }
}
