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

const LAST: u64 = 9_999_999_999;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub seq: u64,
    pub chain: Hash,
    pub roster: Roster,
    pub device: DeviceId,
    pub files: Vec<(VaultPath, Remote)>,
}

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

pub fn prefix(vault: &VaultId) -> String {
    format!("stacks/{vault}/snap/")
}

pub fn key(vault: &VaultId, seq: u64) -> String {
    format!("{}{:010}", prefix(vault), LAST.saturating_sub(seq))
}

pub fn write(snapshot: &Snapshot, secrets: &Secrets, id: &Identity, chance: &dyn Chance) -> Result<Vec<u8>, SyncError> {
    let Snapshot { seq, chain, ref roster, device, ref files } = *snapshot;
    let secret = secrets.key(roster.epoch).ok_or_else(|| SyncError::Keys(roster.epoch.to_string()))?;
    let files: Vec<_> = files.iter().map(|(path, remote)| FileRef { path, remote }).collect();
    let wire = Wire { seq, chain, roster, device, files };
    Spot { kind: &SNAPSHOT, vault: &secrets.vault, seq }.write(&wire, (roster.epoch, secret), id, chance)
}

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

fn is_sound(snapshot: &Snapshot) -> bool {
    let (seq, mut ids, mut paths) = (snapshot.seq, HashSet::new(), HashSet::new());
    snapshot.roster.members.iter().all(|m| ids.insert(m.id) && is_itself(m) && m.since <= seq && m.until <= Some(seq))
        && snapshot.files.iter().all(|(path, remote)| paths.insert(path) && remote.seq <= seq)
}

#[cfg(test)]
mod tests;
