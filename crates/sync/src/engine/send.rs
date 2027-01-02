use std::collections::{BTreeSet, HashMap, HashSet};

use logic::path::VaultPath;

use super::{
    Engine, Report, Step,
    cargo::{Cargo, PIECE},
    contents::AT_ONCE,
    plan::Plan,
    pull::SNAPSHOTS,
};
use crate::{
    crypto::seal::{Hasher, sha256},
    doors::Created,
    error::{FolderError, SyncError},
    log::{self, Entry, FileChange, MOST_FILES, Revoke},
    model::{Changes, Claim, Hash, Head, Local, Member, Version},
    snapshot::{self, Snapshot},
};

const SMALL: u64 = 1 << 20;
const BATCH_BYTES: u64 = 256 << 20;
const SNAPSHOT_EVERY: u64 = 256;

impl Engine {
    pub(super) async fn send(
        &mut self,
        plan: &Plan,
        aside: &mut BTreeSet<VaultPath>,
        report: &mut Report,
    ) -> Result<(), SyncError> {
        let of = plan.send.len() + plan.send_deletion.len();
        if of == 0 {
            return Ok(());
        }
        (self.tell)(Step::Sending { done: 0, of });
        let (paths, deleted) = self.batch(plan);
        let mut files = Vec::new();
        for (path, sent) in self.upload(&paths, of).await? {
            match sent {
                Ok(version) => files.push(self.change(path, Some(version))),
                Err(e @ FolderError::Gone) => return Err(e.into()),
                Err(e) => {
                    if !matches!(e, FolderError::Changed(_) | FolderError::NotFound(_)) {
                        report.problem(&path, &e);
                    }
                    report.again.push(path.clone());
                    aside.insert(path);
                }
            }
        }
        files.extend(deleted.into_iter().map(|path| self.change(path, None)));
        let n = files.len();
        if n > 0 && self.append(files, None, None).await? {
            report.sent += n;
        }
        Ok(())
    }

    fn batch(&self, plan: &Plan) -> (Vec<VaultPath>, Vec<VaultPath>) {
        let mut gone: HashMap<Hash, Vec<&VaultPath>> = HashMap::new();
        for path in &plan.send_deletion {
            let hash = self.row(path).agreed.as_ref().map(|v| v.hash).unwrap_or_default();
            gone.entry(hash).or_default().push(path);
        }
        let (mut send, mut deleted, mut bytes) = (Vec::new(), Vec::new(), 0);
        for path in &plan.send {
            let Some(Local { look, hash, .. }) = self.row(path).local else { continue };
            if !send.is_empty() && (send.len() + deleted.len() + 2 > MOST_FILES || bytes + look.size > BATCH_BYTES) {
                return (send, deleted);
            }
            bytes += look.size;
            deleted.extend(gone.get_mut(&hash).and_then(Vec::pop).cloned());
            send.push(path.clone());
        }
        let paired: HashSet<&VaultPath> = deleted.iter().collect();
        let others: Vec<_> = plan.send_deletion.iter().filter(|p| !paired.contains(p)).cloned().collect();
        let room = MOST_FILES - send.len() - deleted.len();
        deleted.extend(others.into_iter().take(room));
        (send, deleted)
    }

    fn change(&self, path: VaultPath, now: Option<Version>) -> FileChange {
        let was = self.saved.rows.get(&path).and_then(|row| row.there()).map(|v| v.hash);
        FileChange { path, was, now, more: Default::default() }
    }

    async fn upload(
        &mut self,
        paths: &[VaultPath],
        of: usize,
    ) -> Result<Vec<(VaultPath, Result<Version, FolderError>)>, SyncError> {
        let wanted: HashSet<Hash> = paths.iter().filter_map(|p| Some(self.row(p).local?.hash)).collect();
        let versions = self.saved.rows.values().flat_map(|row| [row.there(), row.agreed.as_ref()]).flatten();
        let known = versions.filter(|v| wanted.contains(&v.hash) && (v.size == 0 || !v.pieces.is_empty()));
        let known: HashMap<Hash, Version> = known.map(|v| (v.hash, v.clone())).collect();
        let mut cargo = Cargo::new(self)?;
        let mut done = Vec::new();
        for path in paths {
            self.go_on()?;
            (self.tell)(Step::Sending { done: done.len(), of });
            let Some(local) = self.row(path).local else { continue };
            let version = match known.get(&local.hash) {
                Some(version) => Ok(Version { mtime: local.look.mtime_ns / 1_000_000, ..version.clone() }),
                None => self.load(path, &local, &mut cargo).await?,
            };
            done.push((path.clone(), version));
        }
        cargo.close();
        while let Some(pieces) = cargo.landed().await? {
            self.commit(Changes { sent: pieces, ..Changes::default() })?;
        }
        Ok(done)
    }

    async fn load(
        &mut self,
        path: &VaultPath,
        local: &Local,
        cargo: &mut Cargo,
    ) -> Result<Result<Version, FolderError>, SyncError> {
        let row = self.row(path);
        for piece in [row.there(), row.agreed.as_ref()].into_iter().flatten().flat_map(|v| &v.pieces) {
            cargo.known.insert(piece.id, piece.clone());
        }
        let mut file = match self.doors.folder.open(path) {
            Ok(file) => file,
            Err(e) => return Ok(Err(e)),
        };
        let (mut hasher, mut pieces, mut size) = (Hasher::new(), Vec::new(), 0);
        loop {
            self.go_on()?;
            let mut bytes = Vec::new();
            let mut part = std::io::Read::take(&mut file, PIECE as u64);
            if let Err(e) = std::io::Read::read_to_end(&mut part, &mut bytes) {
                return Ok(Err(FolderError::Io(path.clone(), e.to_string())));
            }
            if bytes.is_empty() {
                break;
            }
            size += bytes.len() as u64;
            hasher.update(&bytes);
            pieces.push(cargo.load(&bytes, local.look.size <= SMALL)?);
            while cargo.flying.len() >= AT_ONCE {
                let landed = cargo.landed().await?.unwrap_or_default();
                self.commit(Changes { sent: landed, ..Changes::default() })?;
            }
        }
        if hasher.finish() != local.hash {
            return Ok(Err(FolderError::Changed(path.clone())));
        }
        Ok(Ok(Version { hash: local.hash, size, mtime: local.look.mtime_ns / 1_000_000, pieces }))
    }

    pub(crate) async fn append(
        &mut self,
        files: Vec<FileChange>,
        admit: Option<Member>,
        revoke: Option<Revoke>,
    ) -> Result<bool, SyncError> {
        self.check_head().await?;
        let Head { seq, chain } = self.saved.head;
        let entry = Entry {
            seq: seq + 1,
            prev: chain,
            epoch: self.saved.roster.epoch,
            device: self.identity.id,
            at: self.doors.clock.now_ms(),
            salt: None,
            files,
            admit,
            revoke,
            more: Default::default(),
        };
        let bytes = log::write(&entry, &self.secrets, &self.identity, &*self.doors.chance)?;
        let head = Head { seq: entry.seq, chain: sha256(&bytes) };
        let mut claims = self.saved.claims.clone();
        claims.push(Claim { seq: head.seq, object: head.chain });
        self.commit(Changes { claims: Some(claims), ..Changes::default() })?;
        if self.doors.bucket.create(&log::key(&self.secrets.vault, head.seq), bytes).await? == Created::Taken {
            return Ok(false);
        }
        self.apply(&entry, head, true)?;
        self.commit(Changes { clear_sent: true, ..Changes::default() })?;
        if head.seq.is_multiple_of(SNAPSHOT_EVERY) {
            self.try_write_snapshot().await;
        }
        Ok(true)
    }

    pub(crate) async fn try_write_snapshot(&self) {
        self.write_snapshot().await.ok();
    }

    async fn write_snapshot(&self) -> Result<(), SyncError> {
        let Head { seq, chain } = self.saved.head;
        let files = self.saved.rows.iter().filter_map(|(path, row)| Some((path.clone(), row.remote.clone()?)));
        let snapshot = Snapshot {
            seq,
            chain,
            roster: self.saved.roster.clone(),
            device: self.identity.id,
            files: files.collect(),
        };
        let bytes = snapshot::write(&snapshot, &self.secrets, &self.identity, &*self.doors.chance)?;
        self.doors.bucket.create(&snapshot::key(&self.secrets.vault, seq), bytes).await?;
        let names = self.doors.bucket.list(&snapshot::prefix(&self.secrets.vault), 2 * SNAPSHOTS).await?;
        for old in names.iter().skip(SNAPSHOTS) {
            self.doors.bucket.delete(old).await?;
        }
        Ok(())
    }
}
