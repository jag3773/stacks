use logic::path::VaultPath;

use super::{Engine, Report, contents::damaged, plan::Plan, settle::Aside};
use crate::{
    crypto::seal::Hasher,
    doors::Staged,
    error::{FolderError, SyncError},
    model::{Hash, Version},
};

pub(super) const HELD: u64 = 32 << 20;
const WINDOW: usize = 4;

pub(super) struct Partial {
    of: VaultPath,
    path: VaultPath,
    hash: Hash,
    staged: Box<dyn Staged>,
    hasher: Hasher,
    done: usize,
    at_once: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Large {
    Fetch,
    Merge,
    GiveWay,
}

impl Engine {
    pub(super) async fn settle_large(
        &mut self,
        plan: &Plan,
        aside: &mut Aside,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        let all = || plan.large.iter().filter(|(path, _)| !aside.contains(path));
        let begun = self.partial.as_ref().and_then(|partial| all().find(|(path, _)| *path == partial.of));
        let Some((path, what)) = begun.or_else(|| all().next()) else { return Ok(()) };
        let done = match what {
            Large::Fetch => return self.fetch(std::slice::from_ref(path), aside, report).await,
            Large::Merge => self.merge(path, report).await,
            Large::GiveWay => self.give_way(path, report).await,
        };
        self.note(path, done, aside, report)
    }

    pub(super) fn forget_partial(&mut self, aside: &Aside) {
        self.partial = self.partial.take().filter(|partial| aside.contains(&partial.of));
    }

    pub(super) async fn download(
        &mut self,
        of: &VaultPath,
        path: &VaultPath,
        version: &Version,
    ) -> Result<Option<Box<dyn Staged>>, SyncError> {
        let large = version.size > HELD;
        let begun = if large { self.partial.take() } else { None };
        let mut partial = match begun.filter(|p| p.path == *path && p.hash == version.hash) {
            Some(partial) => partial,
            None => Partial {
                of: of.clone(),
                path: path.clone(),
                hash: version.hash,
                staged: self.doors.folder.stage(path)?,
                hasher: Hasher::new(),
                done: 0,
                at_once: WINDOW,
            },
        };
        while partial.done < version.pieces.len() {
            let received = self.slice(&mut partial, version).await;
            let torn = matches!(received, Err(SyncError::Folder(_)));
            if large && !torn && (received.is_err() || partial.done < version.pieces.len()) {
                self.partial = Some(partial);
                return received.map(|()| None);
            }
            received?;
        }
        if partial.hasher.finish() == version.hash { Ok(Some(partial.staged)) } else { Err(damaged()) }
    }

    async fn slice(&self, partial: &mut Partial, version: &Version) -> Result<(), SyncError> {
        let left = &version.pieces[partial.done..];
        let window = &left[..left.len().min(partial.at_once)];
        let (pieces, ended) = self.gather_some(window).await;
        for piece in window {
            let Some(bytes) = pieces.get(&piece.id) else {
                partial.at_once = 1;
                return ended.and(Err(damaged()));
            };
            partial.hasher.update(bytes);
            let written = partial.staged.write_all(bytes);
            written.map_err(|e| FolderError::Io(partial.path.clone(), e.to_string()))?;
            partial.done += 1;
        }
        partial.at_once = (2 * partial.at_once).min(WINDOW);
        ended
    }
}
