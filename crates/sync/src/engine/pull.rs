//! Reads the log from where this device was, and what each entry means for what it remembers.

use futures::future::try_join_all;

use super::{Engine, Step};
use crate::{
    crypto::seal::sha256,
    error::SyncError,
    log::{self, Entry, Read},
    model::{Changes, Hash, Head, Remote, Row},
    snapshot,
};

/// Entries asked for at once by a device that was away.
const AHEAD: u64 = 8;
pub(super) const MOST_ENTRY: u64 = 64 << 20;
/// Up to this many entries, a device that has files reads the whole log rather than a snapshot: the log says which of
/// its files are only old, where a snapshot would have them kept twice.
const WHOLE_LOG: u64 = 5_000;
const MOST_SNAPSHOT: u64 = 512 << 20;
/// Snapshots kept, and tried by a new device.
pub(super) const SNAPSHOTS: usize = 3;

/// What the wrapped key of a new epoch is bound to.
pub(crate) fn rotation(vault: &crate::VaultId, epoch: crate::Epoch) -> Vec<u8> {
    [b"stacks sync v1 rotation".as_slice(), &vault.0.0, &epoch.to_le_bytes()].concat()
}

impl Engine {
    /// The last entry read must still be there, and the same: a bucket that was emptied or restored would otherwise
    /// take the place of this device's newer files.
    pub(super) async fn check_head(&self) -> Result<(), SyncError> {
        let Head { seq, chain } = self.saved.head;
        if seq == 0 {
            return Ok(());
        }
        match self.doors.bucket.read(&log::key(&self.secrets.vault, seq), None, MOST_ENTRY).await? {
            Some(bytes) if sha256(&bytes) == chain => Ok(()),
            _ => Err(SyncError::WentBack),
        }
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
                let Some(bytes) = bytes else { return self.check_end() };
                (self.tell)(Step::Reading);
                self.take(bytes)?;
            }
            width = (2 * width).min(AHEAD);
        }
    }

    /// A key is kept only once the entry that brought it was read, or with the invitation of a device that read it. A
    /// log that ends before that entry was cut: by a backup put back, or by the device the entry took off, which would
    /// then go on writing under the old key to those who start from nothing. So was one that does not know this device.
    fn check_end(&self) -> Result<(), SyncError> {
        let newest = self.secrets.keys.iter().map(|(epoch, _)| *epoch).max();
        let roster = &self.saved.roster;
        let whole = self.saved.head.seq > 0 && newest <= Some(roster.epoch) && roster.active(&self.identity.id);
        if whole { Ok(()) } else { Err(SyncError::WentBack) }
    }

    /// The object that follows the last one read.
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

    /// What an entry changes. `ours`: this device wrote it, from what its folder held.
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
            changes.rows.push((file.path.clone(), learn(self.row(&file.path), remote, ours)));
        }
        if entry.admit.is_some() || entry.revoke.is_some() {
            self.take_members(entry)?;
            changes.roster = Some(log::apply(&self.saved.roster, entry));
        }
        // An entry has this number now, ours or not: no claim on it or before is of use.
        if self.saved.claims.iter().any(|c| c.seq <= head.seq) {
            changes.claims = Some(self.saved.claims.iter().filter(|c| c.seq > head.seq).cloned().collect());
        }
        self.commit(changes)
    }

    /// Keeps the new key and the devices to trust, before the entry that brought them counts as read.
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
                // Read before, and another now: the device that was taken off put a removal of its own in its place. One
                // that joined later has the key from its host, and is not named here.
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

    /// A device that knows nothing starts from the newest snapshot it may trust, and otherwise reads the whole log.
    async fn start_from_snapshot(&mut self) -> Result<(), SyncError> {
        let names = self.doors.bucket.list(&snapshot::prefix(&self.secrets.vault), SNAPSHOTS).await?;
        let holds_files = self.saved.rows.values().any(|row| row.local.is_some());
        for name in names {
            let Some(number) = name.rsplit('/').next().and_then(|n| n.parse().ok()) else { continue };
            let Some(bytes) = self.doors.bucket.read(&name, None, MOST_SNAPSHOT).await? else { continue };
            let Some(snapshot) = snapshot::read(&bytes, number, &self.secrets)? else { continue };
            if holds_files && snapshot.seq <= WHOLE_LOG {
                return Ok(());
            }
            let rows = snapshot.files.into_iter().map(|(path, remote)| {
                let row = learn(self.row(&path), remote, false);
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
}

/// A row once the log says something new of its path.
fn learn(row: Row, remote: Remote, ours: bool) -> Row {
    let now = remote.version.as_ref();
    let held = |hash: Hash| row.local.is_some_and(|l| l.hash == hash);
    let agreed = match now {
        Some(version) if ours => Some(version.clone()),
        None if ours => None,
        // The folder holds this very version, from before this device lost its memory, or by another way, as a `git pull`
        // on both: what the log says next came after it.
        Some(version) if !row.left_out && held(version.hash) => Some(version.clone()),
        _ => row.agreed.clone(),
    };
    Row { agreed, buried: ours && now.is_none(), remote: Some(remote), ..row }
}
