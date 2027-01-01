//! Sends what this device has and the log has not: the contents first, then the entry that names them. An entry is
//! written only if no other device took its number; otherwise the log is read again, and everything decided again.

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

/// A file up to this size is one piece, put with others in one object.
const SMALL: u64 = 1 << 20;
/// What one entry may bring: others then see a first upload advance, and one cut short keeps most of its work.
const BATCH_BYTES: u64 = 256 << 20;
/// A snapshot is written every so many entries.
const SNAPSHOT_EVERY: u64 = 256;

impl Engine {
    /// Sends a part of what the plan says, as one entry. The caller plans again until nothing is left.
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

    /// As many as an entry takes. The two halves of a move go together, so that no one sees a file deleted that only
    /// has another name.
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
                // What is left waits, deletions too: one of them may be the other half of a move.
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

    /// The version of each file, once its contents are in the bucket.
    async fn upload(
        &mut self,
        paths: &[VaultPath],
        of: usize,
    ) -> Result<Vec<(VaultPath, Result<Version, FolderError>)>, SyncError> {
        let wanted: HashSet<Hash> = paths.iter().filter_map(|p| Some(self.row(p).local?.hash)).collect();
        let versions = self.saved.rows.values().flat_map(|row| [row.there(), row.agreed.as_ref()]).flatten();
        // A conflict gives a version without its pieces: it says what was agreed, not where it is.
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

    /// Cuts a file, and loads the pieces the bucket has not. The file must hold what was read of it before, or it will
    /// be looked at again.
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

    /// Puts an entry at the end of the log. `false`: another device was first, and the log must be read again.
    pub(crate) async fn append(
        &mut self,
        files: Vec<FileChange>,
        admit: Option<Member>,
        revoke: Option<Revoke>,
    ) -> Result<bool, SyncError> {
        // Written after a gap, it would hide for ever that the bucket was put back to an older state.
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
        // Written down first: if the answer is lost, this is how the entry is known again.
        let mut claims = self.saved.claims.clone();
        claims.push(Claim { seq: head.seq, object: head.chain });
        self.commit(Changes { claims: Some(claims), ..Changes::default() })?;
        if self.doors.bucket.create(&log::key(&self.secrets.vault, head.seq), bytes).await? == Created::Taken {
            return Ok(false);
        }
        self.apply(&entry, head, true)?;
        self.commit(Changes { clear_sent: true, ..Changes::default() })?;
        if head.seq.is_multiple_of(SNAPSHOT_EVERY) {
            self.shorten().await;
        }
        Ok(true)
    }

    /// Writes a snapshot, for a new device to start from. It only spares it time: the log says the same, so one that
    /// cannot be written stops nothing.
    pub(crate) async fn shorten(&self) {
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
        // Taken: another device wrote the same state.
        self.doors.bucket.create(&snapshot::key(&self.secrets.vault, seq), bytes).await?;
        let names = self.doors.bucket.list(&snapshot::prefix(&self.secrets.vault), 2 * SNAPSHOTS).await?;
        for old in names.iter().skip(SNAPSHOTS) {
            self.doors.bucket.delete(old).await?;
        }
        Ok(())
    }
}
