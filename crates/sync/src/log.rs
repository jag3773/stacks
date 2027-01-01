//! The log: numbered entries, each naming the one before it. This file owns their form in the bucket, and says which
//! of them count (`log/judge.rs`).
//!
//! What the log promises, and what it does not:
//! - The bucket's owner has no key. Whatever they put, move, replace or remove, no entry of theirs counts.
//! - A device taken off still has its old keys, and perhaps its access to the bucket. Nothing it writes counts for a
//!   device that read the entry that took it off. One that has not yet read that entry cannot know: as long as the
//!   access is not taken away at the provider's, the device taken off could hide that entry, and go on as before.
//! - Both can take a number first, and replace or remove objects: that stops the sync, and changes no file.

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
    crypto::{identity::Identity, seal::Hasher},
    doors::Chance,
    error::SyncError,
    model::{DeviceId, Epoch, Hash, Member, Roster, Secrets, VaultId, Version},
    signed::{ENTRY, Spot, path},
};

/// The most files in one entry.
pub const MOST_FILES: usize = 1000;

/// What happened to one file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    #[serde(with = "path")]
    pub path: VaultPath,
    /// What the log said the file held before, if anything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Hash>,
    /// `None`: deleted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<Version>,
    /// What a newer version of the program said of it.
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// A vault key, for one device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wrapped {
    pub to: DeviceId,
    /// What `crypto::kem::wrap` made of it.
    pub key: String,
}

/// Takes a device off. From the next entry on, the key number `epoch` is in use.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revoke {
    pub device: DeviceId,
    pub epoch: Epoch,
    /// The new key, for each device that stays.
    pub keys: Vec<Wrapped>,
}

/// One step of the vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub seq: u64,
    /// The SHA-256 of the object before it, as it is in the bucket; zeros in the first.
    pub prev: Hash,
    /// The key it is sealed under.
    pub epoch: Epoch,
    /// Who wrote it.
    pub device: DeviceId,
    /// When, in milliseconds since 1970, by that device's own clock. It may be wrong, and nothing depends on it.
    pub at: i64,
    /// In the first entry: what the vault's name is made of, with the keys of the device that made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salt: Option<Hash>,
    #[serde(default)]
    pub files: Vec<FileChange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admit: Option<Member>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revoke: Option<Revoke>,
    /// What a newer version of the program said. Kinds of items may be added so; what would change which entries count
    /// needs a new version byte, or devices of two versions would not agree on the vault.
    #[serde(flatten)]
    pub more: Map<String, Value>,
}

/// The name of entry `seq` in the bucket.
pub fn key(vault: &VaultId, seq: u64) -> String {
    format!("stacks/{vault}/log/{seq:010}")
}

/// The object to put in the bucket. An entry that no device would count is refused, as far as it can be told without
/// the members of the vault: the device that wrote it would believe it, alone.
pub fn write(entry: &Entry, secrets: &Secrets, id: &Identity, chance: &dyn Chance) -> Result<Vec<u8>, SyncError> {
    let fault = if entry.device == id.id { judge::fault(entry, &secrets.vault) } else { Some("not by this device") };
    if let Some(why) = fault {
        return Err(SyncError::Damaged(format!("{}: {why}", key(&secrets.vault, entry.seq))));
    }
    let secret = secrets.key(entry.epoch).ok_or_else(|| SyncError::Keys(entry.epoch.to_string()))?;
    let spot = Spot { kind: &ENTRY, vault: &secrets.vault, seq: entry.seq };
    spot.write(entry, (entry.epoch, secret), id, chance)
}

/// What an entry that counts makes of the roster.
pub fn apply(roster: &Roster, entry: &Entry) -> Roster {
    let mut next = Roster { epoch: entry.epoch, members: roster.members.clone() };
    if let Some(member) = &entry.admit {
        // A device taken off and let in again is one member, not two.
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

/// The name of the vault that the device with these keys makes with this salt. Written in base64, each key has one
/// length only, so no other three give the same bytes.
pub fn vault_id(sign: &str, kem: &str, salt: &Hash) -> VaultId {
    let mut hasher = Hasher::new();
    for part in [b"stacks vault v1", sign.as_bytes(), kem.as_bytes(), &salt.0] {
        hasher.update(part);
    }
    VaultId(hasher.finish())
}
