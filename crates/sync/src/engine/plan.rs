//! What is to be done for each path, decided before anything is.

use std::collections::{BTreeSet, HashMap, HashSet};

use logic::{
    path::VaultPath,
    sync::{
        filter::Verdict,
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

/// So few files missing at once are a person's doing, if others are left.
const FEW: usize = 20;

#[derive(Debug, Default)]
pub(super) struct Plan {
    pub agree: Vec<VaultPath>,
    /// From, and to: deleted there and created there with the same content.
    pub rename: Vec<(VaultPath, VaultPath)>,
    pub fetch: Vec<VaultPath>,
    pub merge: Vec<VaultPath>,
    pub keep_both: Vec<VaultPath>,
    pub trash: Vec<VaultPath>,
    pub send: Vec<VaultPath>,
    pub send_deletion: Vec<VaultPath>,
    /// Files whose name is a folder's too.
    pub give_way: Vec<VaultPath>,
    /// To receive once all the rest is done, one slice at a time.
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
    /// `aside` are the paths to leave alone for now; `sure`: the user confirmed every deletion of this device.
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
            if self.left_out(path, row) {
                leave(&mut changes, path, row);
                continue;
            }
            // A file that seems gone may only be out of the rules' reach, as one grown past the size they allow. The
            // disk has the last word, and tells apart two names that differ by their letters.
            let hidden = match row.local.is_none() {
                true => self.doors.folder.look(path),
                false => Ok(None),
            };
            let hidden = match hidden {
                Ok(look) => look,
                Err(FolderError::Gone) => return Err(FolderError::Gone.into()),
                // A folder that cannot be read says nothing of what is in it, and stops nothing else.
                Err(e) => {
                    aside.insert(path.clone());
                    refused.push(path.clone());
                    // Of one that is gone everywhere, nothing was to be done.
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
                // Made here a moment ago, and not read yet; or no file, and then it is in the way for good. Nothing is
                // received for a name that is taken.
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
            // A deletion asks nothing of what stands there.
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
        // A yes is to these files: it is over for those that are back, or sent.
        self.sure.retain(|path| plan.send_deletion.contains(path));
        let missing = if sure { BTreeSet::new() } else { self.missing(&plan) };
        let lost = missing.len();
        let counts = |path: &VaultPath, row: &Row| row.agreed.is_some() && !row.left_out && !self.sure.contains(path);
        let agreed = self.saved.rows.iter().filter(|(path, row)| counts(path, row)).count();
        // An empty folder is what is left of a disk that was not mounted: no number is small enough then.
        let empty = !self.saved.rows.values().any(|row| row.local.is_some() && !row.left_out);
        if lost > FEW.max(agreed / 2) || empty && lost > 0 {
            self.missing = missing;
            return Err(SyncError::ManyDeletions(lost));
        }
        Ok(plan)
    }

    /// The user said yes to the files `SyncError::ManyDeletions` counted. It holds until they are sent, and for no other.
    pub fn confirm_missing(&mut self) {
        self.sure.append(&mut self.missing);
    }

    /// By its size here or there: a device that refuses large files does not fetch one, nor send one.
    fn left_out(&self, path: &VaultPath, row: &Row) -> bool {
        let out = |size| matches!(self.rules.judge(path, size), Verdict::LeftOut(_));
        match (row.local, row.there()) {
            (None, None) => out(0),
            (local, there) => local.is_some_and(|l| out(l.look.size)) || there.is_some_and(|v| out(v.size)),
        }
    }

    /// Writes down which files the rules leave out, before anything that may fail: one the user then removes, to make
    /// room, is not a deletion, even if the rules change again before this device could reach the bucket.
    pub(super) fn mark_left_out(&mut self) -> Result<(), SyncError> {
        let mut changes = Changes::default();
        for (path, row) in &self.saved.rows {
            if self.left_out(path, row) {
                leave(&mut changes, path, row);
            }
        }
        if changes.rows.is_empty() { Ok(()) } else { self.commit(changes) }
    }

    /// A file moved on another device is moved here too, and not fetched again and put in the trash. One whose new name is
    /// among the `refused` keeps the old one, until the other is edited: what is here is then an old version.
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

    /// Files missing here that the user said nothing of, and whose content is nowhere else among what is sent: a folder
    /// moved is not a folder deleted.
    fn missing(&self, plan: &Plan) -> BTreeSet<VaultPath> {
        let sent: HashSet<Hash> = plan.send.iter().filter_map(|p| Some(self.saved.rows[p].local?.hash)).collect();
        let content = |p: &VaultPath| self.saved.rows[p].agreed.as_ref().map(|v| v.hash);
        let lost = plan.send_deletion.iter().filter(|p| content(p).is_none_or(|h| !sent.contains(&h)));
        lost.filter(|p| !self.sure.contains(p)).cloned().collect()
    }
}

/// Nothing to decide: the folder, the log and the memory say the same.
fn at_rest(row: &Row) -> bool {
    let (local, agreed, there) = (row.local.map(|l| l.hash), row.agreed.as_ref(), row.there());
    !row.left_out
        && local == there.map(|v| v.hash)
        && local == agreed.map(|v| v.hash)
        && (local.is_some() || row.buried || row.remote.is_none())
}

fn known(row: &Row) -> Known<Hash> {
    let remote = row.there().map(|v| v.hash);
    // What was left out may have gone for any reason, here or there: it is no one's deletion.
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
