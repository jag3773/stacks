use std::collections::BTreeMap;

use logic::path::VaultPath;

use super::{Engine, Report, names::Freed, settle::Aside};
use crate::{
    error::{FolderError, SyncError},
    model::{Hash, Row},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Then {
    seq: u64,
    local: Option<Hash>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Refused(BTreeMap<VaultPath, (Then, bool)>);

impl Engine {
    pub(super) fn retry_all(&mut self) {
        self.refused = Refused::default();
    }

    pub(super) fn release(&mut self, paths: &[VaultPath]) {
        if !self.refused.0.is_empty() {
            let (changed, all) = (Freed::by(paths.iter()), paths.iter().any(VaultPath::is_root));
            self.refused.0.retain(|path, (_, tried)| *tried || !all && !changed.block(path, None));
        }
    }

    pub fn is_refused(&self, path: &VaultPath) -> bool {
        self.refused.0.get(path).is_some_and(|(then, _)| *then == self.now(path))
    }

    fn now(&self, path: &VaultPath) -> Then {
        let local = self.saved.rows.get(path).and_then(|row| row.local).map(|local| local.hash);
        Then { seq: self.seq(path), local }
    }

    pub(super) fn note_refusal(&mut self, path: &VaultPath, why: &SyncError) {
        let tried = !matches!(why, SyncError::Folder(FolderError::Taken(_)));
        self.refused.0.insert(path.clone(), (self.now(path), tried));
    }

    pub(super) fn stick(&mut self, report: &Report, noted: &mut usize) {
        for problem in &report.problems[*noted..] {
            let now = self.now(&problem.path);
            self.refused.0.entry(problem.path.clone()).or_insert((now, false));
        }
        *noted = report.problems.len();
    }

    pub(super) fn leave_refused(&mut self, aside: &mut Aside) {
        let mut refused = std::mem::take(&mut self.refused);
        refused.0.retain(|path, (then, _)| *then == self.now(path));
        aside.extend(refused.0.keys().cloned());
        self.refused = refused;
    }
}

pub(super) fn may_be_moved(from: &Row, to: &Row) -> bool {
    let seq = |row: &Row| row.remote.as_ref().map(|remote| remote.seq);
    from.local.map(|l| l.hash) == to.there().map(|v| v.hash) && seq(from) <= seq(to)
}
