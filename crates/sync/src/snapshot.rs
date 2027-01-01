//! Snapshots: what the log says so far, in one object, so that a new device need not read the log from its start. This
//! file owns their form in the bucket, and says which are believed.
//!
//! A snapshot is its author's word, where the log proves itself. It is believed only from a device this one trusts
//! already. Any other is passed over, and the log is read from its first entry: slower, and always right.

use std::collections::HashSet;

use logic::path::VaultPath;
use serde::{Deserialize, Serialize};

use crate::{
    crypto::identity::Identity,
    doors::Chance,
    error::SyncError,
    model::{DeviceId, Hash, Remote, Roster, Secrets, VaultId},
    signed::{self, SNAPSHOT, Spot, is_itself, path},
};

/// Names count down from here, so that a listing gives the newest first.
const LAST: u64 = 9_999_999_999;

/// The vault after entry `seq`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub seq: u64,
    /// The SHA-256 of that entry as it is in the bucket: the next one names it.
    pub chain: Hash,
    pub roster: Roster,
    /// Who wrote it.
    pub device: DeviceId,
    /// The newest the log says of each path, deleted ones included.
    pub files: Vec<(VaultPath, Remote)>,
}

/// As it is written. Fields added later are passed over by this version.
#[derive(Serialize, Deserialize)]
struct Wire<R, F> {
    seq: u64,
    chain: Hash,
    roster: R,
    device: DeviceId,
    files: F,
}

#[derive(Serialize)]
struct FileRef<'a> {
    #[serde(with = "path")]
    path: &'a VaultPath,
    remote: &'a Remote,
}

#[derive(Deserialize)]
struct File {
    #[serde(with = "path")]
    path: VaultPath,
    remote: Remote,
}

/// Where the snapshots of a vault are.
pub fn prefix(vault: &VaultId) -> String {
    format!("stacks/{vault}/snap/")
}

/// The name of the snapshot taken after entry `seq`.
pub fn key(vault: &VaultId, seq: u64) -> String {
    format!("{}{:010}", prefix(vault), LAST.saturating_sub(seq))
}

/// The object to put in the bucket.
pub fn write(snapshot: &Snapshot, secrets: &Secrets, id: &Identity, chance: &dyn Chance) -> Result<Vec<u8>, SyncError> {
    let Snapshot { seq, chain, ref roster, device, ref files } = *snapshot;
    let secret = secrets.key(roster.epoch).ok_or_else(|| SyncError::Keys(roster.epoch.to_string()))?;
    let files: Vec<_> = files.iter().map(|(path, remote)| FileRef { path, remote }).collect();
    let wire = Wire { seq, chain, roster, device, files };
    Spot { kind: &SNAPSHOT, vault: &secrets.vault, seq }.write(&wire, (roster.epoch, secret), id, chance)
}

/// Reads the snapshot whose name ends in `number`. `None`: it is not to be believed.
///
/// It must be under the newest key this device has. Under a newer one, this device must read the log to learn it. Under
/// an older one, a device was taken off since, and that one could be its author: what this device trusted before may
/// have been put back, as when its state is lost and the log read again from a time when its author was still in.
pub fn read(bytes: &[u8], number: u64, secrets: &Secrets) -> Result<Option<Snapshot>, SyncError> {
    let epoch = signed::epoch(bytes)?;
    Ok(epoch.and_then(|epoch| {
        let newest = secrets.keys.iter().map(|(epoch, _)| *epoch).max();
        let secret = secrets.key(epoch).filter(|_| newest == Some(epoch))?;
        let (seq, vault) = (LAST.checked_sub(number)?, &secrets.vault);
        let opened = Spot { kind: &SNAPSHOT, vault, seq }.open(bytes, secret)?;
        let wire: Wire<Roster, Vec<File>> = serde_json::from_slice(&opened.json).ok()?;
        let author = wire.roster.member(&wire.device).filter(|m| m.until.is_none())?;
        let believed = secrets.trusted.contains(&author.id) && opened.is_by(author);
        let files = wire.files.into_iter().map(|file| (file.path, file.remote)).collect();
        let snapshot = Snapshot { seq: wire.seq, chain: wire.chain, roster: wire.roster, device: wire.device, files };
        (believed && snapshot.seq == seq && snapshot.roster.epoch == epoch && is_sound(&snapshot)).then_some(snapshot)
    }))
}

/// Each device has the name its keys give it: anyone with the key could otherwise sign with keys of their own under a
/// trusted name. And it contradicts neither itself nor its place: even a device that is trusted can have a fault.
fn is_sound(snapshot: &Snapshot) -> bool {
    let (seq, mut ids, mut paths) = (snapshot.seq, HashSet::new(), HashSet::new());
    snapshot.roster.members.iter().all(|m| ids.insert(m.id) && is_itself(m) && m.since <= seq && m.until <= Some(seq))
        && snapshot.files.iter().all(|(path, remote)| paths.insert(path) && remote.seq <= seq)
}

#[cfg(test)]
mod tests;
