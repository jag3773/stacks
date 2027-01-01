//! Brings the folder to what the log says. Every change names the content it expects to replace, so that what another
//! program writes meanwhile is never lost: the file is then left for the next look.

use std::{
    collections::{BTreeSet, HashMap},
    io::Write,
};

use logic::path::VaultPath;

use super::{
    Engine, Report, Step,
    contents::{damaged, whole},
    large::HELD,
    looking::{READ, read},
    names::Freed,
    plan::Plan,
};
use crate::{
    crypto::seal::Hasher,
    doors::{Expect, Staged},
    error::{FolderError, SyncError},
    model::{Changes, Hash, Local, Row, Version},
};

pub(super) type Aside = BTreeSet<VaultPath>;

impl Engine {
    pub(super) async fn settle(
        &mut self,
        plan: &Plan,
        aside: &mut Aside,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        let agree = plan.agree.iter().map(|path| (path.clone(), agreed(self.row(path)))).collect();
        self.commit(Changes { rows: agree, ..Changes::default() })?;
        for path in &plan.give_way {
            self.go_on()?;
            let gave = self.give_way(path, report).await;
            self.note(path, gave, aside, report)?;
        }
        // What can be written at once comes before the trash: cut short there, the folder misses nothing.
        let freed = Freed::by(plan.trash.iter().chain(plan.rename.iter().map(|(from, _)| from)));
        let (mut late, moves): (Vec<_>, Vec<_>) =
            plan.rename.iter().partition(|(from, to)| freed.block(to, Some(from)));
        let (blocked, free): (Vec<VaultPath>, _) = plan.fetch.iter().cloned().partition(|path| freed.block(path, None));
        self.follow_all(&moves, aside, report)?;
        if self.relettered.is_some() {
            return Ok(());
        }
        self.fetch(&free, aside, report).await?;
        for path in &plan.merge {
            self.go_on()?;
            let merged = self.merge(path, report).await;
            self.note(path, merged, aside, report)?;
        }
        for path in &plan.keep_both {
            self.go_on()?;
            let kept = self.keep_both(path, report).await;
            self.note(path, kept, aside, report)?;
        }
        for path in &plan.trash {
            self.trash(path, aside, report)?;
        }
        // Each move may free the name the next one takes.
        while !late.is_empty() {
            let freed = Freed::by(late.iter().map(|(from, _)| from));
            let (wait, ready): (Vec<_>, Vec<_>) = late.iter().partition(|(from, to)| freed.block(to, Some(from)));
            if ready.is_empty() {
                // Each waits for another. One goes, to be received again under its new name in the next round of this
                // pass, and lets the others through.
                let (from, _) = late.remove(0);
                self.trash(from, aside, report)?;
                continue;
            }
            self.follow_all(&ready, aside, report)?;
            if self.relettered.is_some() {
                return Ok(());
            }
            late = wait;
        }
        self.fetch(&blocked, aside, report).await
    }

    fn follow_all(
        &mut self,
        moves: &[&(VaultPath, VaultPath)],
        aside: &mut Aside,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        for (from, to) in moves {
            self.go_on()?;
            let moved = self.follow(from, to);
            self.note(to, moved, aside, report)?;
            if self.relettered.is_some() {
                break;
            }
        }
        Ok(())
    }

    /// One file that fails is set aside, with its reason; what would fail for every file ends the pass.
    pub(super) fn note(
        &mut self,
        path: &VaultPath,
        done: Result<(), SyncError>,
        aside: &mut Aside,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        match done {
            Ok(()) => return Ok(()),
            Err(SyncError::Folder(FolderError::Changed(_) | FolderError::NotFound(_))) => {
                report.again.push(path.clone());
            }
            // A file made here a moment ago, under this very name: it is looked at as any other.
            Err(SyncError::Folder(FolderError::Taken(_))) if matches!(self.doors.folder.look(path), Ok(Some(_))) => {
                report.again.push(path.clone());
            }
            Err(e @ (SyncError::Folder(FolderError::Gone) | SyncError::Bucket(_) | SyncError::State(_))) => {
                return Err(e);
            }
            Err(SyncError::Stopped) => return Err(SyncError::Stopped),
            Err(e) => {
                self.note_refusal(path, &e);
                report.problem(path, &e);
            }
        }
        aside.insert(path.clone());
        Ok(())
    }

    fn trash(&mut self, path: &VaultPath, aside: &mut Aside, report: &mut Report) -> Result<(), SyncError> {
        self.go_on()?;
        let row = self.row(path);
        let Some(local) = row.local else { return Ok(()) };
        let trashed = match self.doors.folder.trash(path, local.hash) {
            Ok(()) => self.commit_row(path, agreed(Row { local: None, ..row })).map(|()| report.trashed += 1),
            Err(e) => Err(e.into()),
        };
        self.note(path, trashed, aside, report)
    }

    pub(super) async fn fetch(
        &mut self,
        paths: &[VaultPath],
        aside: &mut Aside,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        let (mut left, of) = (self.copy_from_here(paths)?, paths.len());
        report.received += of - left.len();
        // Files of one object side by side: they were sent together.
        left.sort_by_key(|(_, version)| version.pieces.first().map(|p| (p.object, p.at)));
        let mut rest = &left[..];
        while !rest.is_empty() {
            self.go_on()?;
            (self.tell)(Step::Receiving { done: of - rest.len(), of });
            let mut held = 0;
            let fits = rest.iter().take_while(|(_, version)| {
                held += version.size;
                held <= HELD
            });
            let (now, later) = rest.split_at(fits.count().max(1));
            rest = later;
            let pieces = match now {
                [(_, large)] if large.size > HELD => HashMap::new(),
                files => self.gather(files.iter().flat_map(|(_, version)| &version.pieces)).await?,
            };
            for (path, version) in now {
                let put = match version.size > HELD {
                    true => self.put_large(path, version).await,
                    false => whole(version, &pieces)
                        .ok_or_else(damaged)
                        .and_then(|all| self.put(path, version, &all).map(|()| true)),
                };
                let put = put.map(|whole| report.received += usize::from(whole));
                self.note(path, put, aside, report)?;
            }
        }
        Ok(())
    }

    /// Puts in place what another file of the folder holds already, and answers what is left to fetch.
    fn copy_from_here(&mut self, paths: &[VaultPath]) -> Result<Vec<(VaultPath, Version)>, SyncError> {
        let wanted = paths.iter().filter_map(|p| Some((p.clone(), self.saved.rows[p].there()?.clone())));
        let wanted: Vec<_> = wanted.collect();
        let mut here: HashMap<Hash, Option<VaultPath>> = wanted.iter().map(|(_, v)| (v.hash, None)).collect();
        for (path, row) in &self.saved.rows {
            if let Some(found) = row.local.and_then(|l| here.get_mut(&l.hash)) {
                *found = Some(path.clone());
            }
        }
        let mut left = Vec::new();
        for (path, version) in wanted {
            let twin = here[&version.hash].as_ref();
            match twin.is_some_and(|twin| self.copy(twin, &path, &version).unwrap_or(false)) {
                true => self.go_on()?,
                false => left.push((path, version)),
            }
        }
        Ok(left)
    }

    fn copy(&mut self, from: &VaultPath, to: &VaultPath, version: &Version) -> Result<bool, SyncError> {
        let io = |e: std::io::Error| FolderError::Io(to.clone(), e.to_string());
        let (mut source, mut staged) = (self.doors.folder.open(from)?, self.doors.folder.stage(to)?);
        let (mut hasher, mut buffer) = (Hasher::new(), vec![0; READ]);
        loop {
            match source.read(&mut buffer).map_err(io)? {
                0 => break,
                n => {
                    hasher.update(&buffer[..n]);
                    staged.write_all(&buffer[..n]).map_err(io)?;
                }
            }
        }
        if hasher.finish() != version.hash {
            return Ok(false);
        }
        self.place(to, staged, version).map(|()| true)
    }

    fn put(&mut self, path: &VaultPath, version: &Version, all: &[u8]) -> Result<(), SyncError> {
        let mut staged = self.doors.folder.stage(path)?;
        staged.write_all(all).map_err(|e| FolderError::Io(path.clone(), e.to_string()))?;
        self.place(path, staged, version)
    }

    /// False: there is more of it to receive.
    async fn put_large(&mut self, path: &VaultPath, version: &Version) -> Result<bool, SyncError> {
        let Some(staged) = self.download(path, path, version).await? else { return Ok(false) };
        self.place(path, staged, version).map(|()| true)
    }

    /// The log's version takes the place of the one the folder held when it was last read.
    fn place(&mut self, path: &VaultPath, staged: Box<dyn Staged>, version: &Version) -> Result<(), SyncError> {
        let row = self.row(path);
        let expect = row.local.map_or(Expect::Absent, |l| Expect::Holds(l.hash));
        let look = staged.place(expect, version.mtime)?;
        let local = Some(Local::new(look, version.hash, self.doors.clock.now_ms()));
        self.commit_row(path, agreed(Row { local, ..row }))
    }

    /// Reads a file again after it was written beside the log's knowledge.
    pub(super) fn look_again(&mut self, path: &VaultPath) -> Result<(), SyncError> {
        let local = read(&*self.doors.folder, path, self.doors.clock.now_ms())?;
        let row = self.row(path);
        self.commit_row(path, Row { local, ..row })
    }
}

/// The folder and the log hold the same now.
pub(super) fn agreed(row: Row) -> Row {
    let agreed = row.there().cloned();
    Row { buried: agreed.is_none() && row.remote.is_some(), agreed, left_out: false, ..row }
}
