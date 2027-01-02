mod judge;

#[cfg(test)]
pub(crate) mod fixture;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod threats;

use logic::path::VaultPath;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use self::judge::{Read, read};
use crate::{
    crypto::{
        identity::Identity,
        seal::{Hasher, sha256},
    },
    doors::{Bucket, Chance},
    error::SyncError,
    model::{DeviceId, Epoch, Hash, Head, Member, Roster, Secrets, VaultId, Version},
    signed::{ENTRY, Spot, path},
};

pub const MOST_FILES: usize = 1000;
pub(crate) const MOST_ENTRY: u64 = 64 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    #[serde(with = "path")]
    pub path: VaultPath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Hash>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<Version>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrapped {
    pub to: DeviceId,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revoke {
    pub device: DeviceId,
    pub epoch: Epoch,
    pub keys: Vec<Wrapped>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    pub prev: Hash,
    pub epoch: Epoch,
    pub device: DeviceId,
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salt: Option<Hash>,
    #[serde(default)]
    pub files: Vec<FileChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admit: Option<Member>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoke: Option<Revoke>,
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

pub fn key(vault: &VaultId, seq: u64) -> String {
    format!("stacks/{vault}/log/{seq:010}")
}

pub async fn holds(bucket: &dyn Bucket, vault: &VaultId, head: Head) -> Result<bool, SyncError> {
    let bytes = bucket.read(&key(vault, head.seq), None, MOST_ENTRY).await?;
    Ok(bytes.is_some_and(|bytes| sha256(&bytes) == head.chain))
}

pub fn write(entry: &Entry, secrets: &Secrets, id: &Identity, chance: &dyn Chance) -> Result<Vec<u8>, SyncError> {
    let fault = if entry.device == id.id { judge::fault(entry, &secrets.vault) } else { Some("not by this device") };
    if let Some(why) = fault {
        return Err(SyncError::Damaged(format!("{}: {why}", key(&secrets.vault, entry.seq))));
    }
    let secret = secrets.key(entry.epoch).ok_or_else(|| SyncError::Keys(entry.epoch.to_string()))?;
    let spot = Spot { kind: &ENTRY, vault: &secrets.vault, seq: entry.seq };
    spot.write(entry, (entry.epoch, secret), id, chance)
}

pub fn apply(roster: &Roster, entry: &Entry) -> Roster {
    let mut next = Roster { epoch: entry.epoch, members: roster.members.clone() };
    if let Some(member) = &entry.admit {
        next.members.retain(|m| m.id != member.id);
        next.members.push(member.clone());
    }
    if let Some(revoke) = &entry.revoke {
        next.epoch = revoke.epoch;
        for member in next.members.iter_mut().filter(|m| m.id == revoke.device && m.until.is_none()) {
            member.until = Some(entry.seq);
        }
    }
    next
}

pub fn vault_id(sign: &str, kem: &str, salt: &Hash) -> VaultId {
    let mut hasher = Hasher::new();
    for part in [b"stacks vault v1", sign.as_bytes(), kem.as_bytes(), &salt.0] {
        hasher.update(part);
    }
    VaultId(hasher.finish())
}
