use futures::future::try_join_all;
use logic::path::VaultPath;

use super::{Engine, Step};
use crate::{
    crypto::seal::sha256,
    error::SyncError,
    log::{self, Entry, MOST_ENTRY, Read},
    model::{Changes, Hash, Head, Remote, Row},
    snapshot,
};

const AHEAD: u64 = 8;
const WHOLE_LOG: u64 = 5_000;
const MOST_SNAPSHOT: u64 = 512 << 20;
pub(super) const SNAPSHOTS: usize = 3;

pub(crate) fn rotation(vault: &crate::VaultId, epoch: crate::Epoch) -> Vec<u8> {
    [b"stacks sync v1 rotation".as_slice(), &vault.0.0, &epoch.to_le_bytes()].concat()
}

impl Engine {
    pub(super) async fn check_head(&self) -> Result<(), SyncError> {
        let head = self.saved.head;
        if head.seq == 0 || log::holds(&*self.doors.bucket, &self.secrets.vault, head).await? {
            return Ok(());
        }
        Err(SyncError::WentBack)
    }

    pub(super) async fn pull(&mut self) -> Result<(), SyncError> {
        if self.saved.head.seq == 0 {
            self.start_from_snapshot().await?;
        }
        let mut width = 1;
        loop {
            self.go_on()?;
            let (first, vault) = (self.saved.head.seq + 1, self.secrets.vault);
            let bucket = &self.doors.bucket;
            let asked = (first..first + width)
                .map(|seq| async move { bucket.read(&log::key(&vault, seq), None, MOST_ENTRY).await });
            let found = try_join_all(asked).await?;
            for bytes in &found {
                let Some(bytes) = bytes else {
                    self.check_end()?;
                    return self.settle_in();
                };
                (self.tell)(Step::Reading);
                self.take(bytes)?;
            }
            width = (2 * width).min(AHEAD);
        }
    }

    fn settle_in(&mut self) -> Result<(), SyncError> {
        if self.saved.newcomer {
            self.commit(Changes { newcomer: Some(false), ..Changes::default() })?;
        }
        Ok(())
    }

    fn check_end(&self) -> Result<(), SyncError> {
        let newest = self.secrets.keys.iter().map(|(epoch, _)| *epoch).max();
        let roster = &self.saved.roster;
        let whole = self.saved.head.seq > 0 && newest <= Some(roster.epoch) && roster.active(&self.identity.id);
        if whole { Ok(()) } else { Err(SyncError::WentBack) }
    }

    fn take(&mut self, bytes: &[u8]) -> Result<(), SyncError> {
        let Head { seq, chain } = self.saved.head;
        let (seq, object) = (seq + 1, sha256(bytes));
        let head = Head { seq, chain: object };
        let ours = self.saved.claims.iter().any(|c| c.seq == seq && c.object == object);
        match log::read(bytes, seq, chain, &self.secrets.vault, &self.secrets.keys, &self.saved.roster)? {
            Read::Counts(entry) => self.apply(&entry, head, ours),
            Read::Void(_) => self.commit(Changes { head: Some(head), ..Changes::default() }),
        }
    }

    pub(super) fn apply(&mut self, entry: &Entry, head: Head, ours: bool) -> Result<(), SyncError> {
        let mut changes = Changes { head: Some(head), ..Changes::default() };
        for file in &entry.files {
            let remote = Remote {
                version: file.now.clone(),
                was: if file.now.is_none() { file.was } else { None },
                seq: entry.seq,
                device: entry.device,
                at: entry.at,
            };
            changes.rows.push((file.path.clone(), self.learn(&file.path, remote, ours)));
        }
        if entry.admit.is_some() || entry.revoke.is_some() {
            self.take_members(entry)?;
            changes.roster = Some(log::apply(&self.saved.roster, entry));
        }
        if self.saved.claims.iter().any(|c| c.seq <= head.seq) {
            changes.claims = Some(self.saved.claims.iter().filter(|c| c.seq > head.seq).cloned().collect());
        }
        self.commit(changes)
    }

    fn take_members(&mut self, entry: &Entry) -> Result<(), SyncError> {
        let mut secrets = self.secrets.clone();
        if let Some(member) = &entry.admit
            && !secrets.trusted.contains(&member.id)
        {
            secrets.trusted.push(member.id);
        }
        if let Some(revoke) = &entry.revoke {
            if revoke.device == self.identity.id {
                return Err(SyncError::Revoked);
            }
            secrets.trusted.retain(|id| *id != revoke.device);
            let wrapped = revoke.keys.iter().find(|k| k.to == self.identity.id);
            let context = rotation(&secrets.vault, revoke.epoch);
            let given = wrapped.and_then(|k| self.identity.kem.unwrap(&context, &k.key));
            match secrets.key(revoke.epoch) {
                None => {
                    let key = given.ok_or_else(|| SyncError::Keys(format!("{} {}", entry.seq, revoke.epoch)))?;
                    secrets.keys.push((revoke.epoch, *key));
                }
                Some(known) if wrapped.is_some() && given.is_none_or(|given| *given != *known) => {
                    return Err(SyncError::WentBack);
                }
                Some(_) => {}
            }
        }
        if secrets != self.secrets {
            self.doors.keys.keep(&secrets).map_err(SyncError::Keys)?;
            self.secrets = secrets;
        }
        Ok(())
    }

    async fn start_from_snapshot(&mut self) -> Result<(), SyncError> {
        let names = self.doors.bucket.list(&snapshot::prefix(&self.secrets.vault), SNAPSHOTS).await?;
        let holds_files = self.saved.rows.values().any(|row| row.local.is_some());
        for name in names {
            let Some(number) = name.rsplit('/').next().and_then(|n| n.parse().ok()) else { continue };
            let Some(bytes) = self.doors.bucket.read(&name, None, MOST_SNAPSHOT).await? else { continue };
            let Some(snapshot) = snapshot::read(&bytes, number, &self.secrets)? else { continue };
            if holds_files && !self.saved.newcomer && snapshot.seq <= WHOLE_LOG {
                return Ok(());
            }
            let rows = snapshot.files.into_iter().map(|(path, remote)| {
                let row = self.learn(&path, remote, false);
                (path, row)
            });
            let changes = Changes {
                rows: rows.collect(),
                head: Some(Head { seq: snapshot.seq, chain: snapshot.chain }),
                roster: Some(snapshot.roster),
                ..Changes::default()
            };
            return self.commit(changes);
        }
        Ok(())
    }

    fn learn(&self, path: &VaultPath, remote: Remote, ours: bool) -> Row {
        let (row, now) = (self.row(path), remote.version.as_ref());
        let held = |hash: Hash| !row.left_out && !self.saved.newcomer && row.local.is_some_and(|l| l.hash == hash);
        let agreed = match now {
            Some(version) if ours || held(version.hash) => Some(version.clone()),
            None if ours => None,
            _ => row.agreed.clone(),
        };
        Row { agreed, buried: (ours || self.saved.newcomer) && now.is_none(), remote: Some(remote), ..row }
    }
}
