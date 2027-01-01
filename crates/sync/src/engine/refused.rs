//! Names this folder refused. Each is tried again once something changed that may have been the reason, or with
//! everything else: not at each look at the log.

use std::collections::BTreeMap;

use logic::path::VaultPath;

use super::{Engine, Report, names::Freed, settle::Aside};
use crate::{
    error::{FolderError, SyncError},
    model::{Hash, Row},
};

/// What the log said of a file that failed for a reason of its own, and what was here then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Then {
    seq: u64,
    local: Option<Hash>,
}

/// The files that failed, and whether something was being done for them. A try makes and removes files and folders
/// around them: what the system tells of that is no reason to try again.
#[derive(Clone, Debug, Default)]
pub(super) struct Refused(BTreeMap<VaultPath, (Then, bool)>);

impl Engine {
    /// Everything is looked at, and tried.
    pub(super) fn retry_all(&mut self) {
        self.refused = Refused::default();
    }

    /// These files changed: what was refused of them is tried again, and any name one of them may have been in the way
    /// of.
    pub(super) fn release(&mut self, paths: &[VaultPath]) {
        if !self.refused.0.is_empty() {
            let (changed, all) = (Freed::by(paths.iter()), paths.iter().any(VaultPath::is_root));
            self.refused.0.retain(|path, (_, tried)| *tried || !all && !changed.block(path, None));
        }
    }

    /// Whether `path` was refused here, and nothing came since, from the log or from the user.
    pub fn is_refused(&self, path: &VaultPath) -> bool {
        self.refused.0.get(path).is_some_and(|(then, _)| *then == self.now(path))
    }

    fn now(&self, path: &VaultPath) -> Then {
        let local = self.saved.rows.get(path).and_then(|row| row.local).map(|local| local.hash);
        Then { seq: self.seq(path), local }
    }

    /// What was done for `path` failed.
    pub(super) fn note_refusal(&mut self, path: &VaultPath, why: &SyncError) {
        let tried = !matches!(why, SyncError::Folder(FolderError::Taken(_)));
        self.refused.0.insert(path.clone(), (self.now(path), tried));
    }

    /// The problems found since the last call, before what comes next from the log is read: that was never tried.
    pub(super) fn stick(&mut self, report: &Report, noted: &mut usize) {
        for problem in &report.problems[*noted..] {
            let now = self.now(&problem.path);
            self.refused.0.entry(problem.path.clone()).or_insert((now, false));
        }
        *noted = report.problems.len();
    }

    /// Sets aside what no pass can settle for now. What changed since is forgotten: the same state again would be
    /// another story.
    pub(super) fn leave_refused(&mut self, aside: &mut Aside) {
        let mut refused = std::mem::take(&mut self.refused);
        refused.0.retain(|path, (then, _)| *then == self.now(path));
        aside.extend(refused.0.keys().cloned());
        self.refused = refused;
    }
}

/// Whether a file that left the name `from` may be the one that came under the name `to`: both are in one entry, or the
/// second in a later one, if it was moved again. Of two empty notes, one may be deleted, and the other an old one.
pub(super) fn may_be_moved(from: &Row, to: &Row) -> bool {
    let seq = |row: &Row| row.remote.as_ref().map(|remote| remote.seq);
    from.local.map(|l| l.hash) == to.there().map(|v| v.hash) && seq(from) <= seq(to)
}
