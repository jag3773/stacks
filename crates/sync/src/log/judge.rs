//! Which entries count. Every device must answer the same for the same bytes, whatever its settings, its clock or
//! what it lacks: nothing here depends on the device that reads, but for a key it does not have, which is an error.

use std::collections::HashSet;

use super::{Entry, MOST_FILES, Revoke, key, vault_id};
use crate::{
    crypto::{kem, sign},
    error::SyncError,
    model::{Epoch, Hash, Member, Roster, VaultId},
    signed::{self, ENTRY, Spot, is_itself},
};

/// What an object of the log is worth.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Counts(Box<Entry>),
    /// It has a number and a place in the chain, and changes nothing else. Why, for whoever looks into it.
    Void(&'static str),
}

/// Why an entry is not taken.
enum Refusal {
    Void(&'static str),
    Stop(SyncError),
}

impl From<&'static str> for Refusal {
    fn from(why: &'static str) -> Self {
        Refusal::Void(why)
    }
}

impl From<SyncError> for Refusal {
    fn from(e: SyncError) -> Self {
        Refusal::Stop(e)
    }
}

/// Reads object `seq`. `prev` is the SHA-256 of the object before it, and `roster` the one in force before this entry:
/// the default one for entry 1.
///
/// Four things are errors, and not void, because a device that went on past them would be wrong for good:
/// - `TooNew`: a newer version of the program wrote it.
/// - `Keys`: it says it is under the key in force, and this device does not have that key. The others may count it. It
///   is not `Revoked`: a device learns that from the entry that takes it off, which is still under a key it has.
/// - `WentBack`: it was written after another entry than the one read here, or under a key that an entry not read here
///   brought. Someone replaced or removed one since. Were it void, its changes would be lost without a word,
///   and written over by whoever missed them.
/// - `Damaged`, for the first entry only: no one but the vault's maker can write it, so another in its place is never
///   the vault. Were it void, the device would take the vault for one with no members.
pub fn read(
    bytes: &[u8],
    seq: u64,
    prev: Hash,
    vault: &VaultId,
    keys: &[(Epoch, [u8; 32])],
    roster: &Roster,
) -> Result<Read, SyncError> {
    match judge(bytes, seq, prev, vault, keys, roster) {
        Ok(entry) => Ok(Read::Counts(Box::new(entry))),
        Err(Refusal::Void(why)) if seq == 1 => Err(SyncError::Damaged(format!("{}: {why}", key(vault, seq)))),
        Err(Refusal::Void(why)) => Ok(Read::Void(why)),
        Err(Refusal::Stop(e)) => Err(e),
    }
}

fn judge(
    bytes: &[u8],
    seq: u64,
    prev: Hash,
    vault: &VaultId,
    keys: &[(Epoch, [u8; 32])],
    roster: &Roster,
) -> Result<Entry, Refusal> {
    let in_force = if seq == 1 { 1 } else { roster.epoch };
    // Before the key is looked for: an entry under an older one is void for all, whether they have it or not. A newer one
    // comes with an entry this device should have read: it is not there any more, and what follows cannot be judged.
    let epoch = signed::epoch(bytes)?.ok_or("not an entry")?;
    if epoch > in_force && seq > 1 {
        return Err(SyncError::WentBack.into());
    }
    if epoch != in_force {
        return Err("not under the key in force".into());
    }
    let (_, secret) =
        keys.iter().find(|(epoch, _)| *epoch == in_force).ok_or_else(|| SyncError::Keys(in_force.to_string()))?;
    let opened = Spot { kind: &ENTRY, vault, seq }.open(bytes, secret).ok_or("it does not open")?;
    let entry: Entry = serde_json::from_slice(&opened.json).map_err(|_| "it cannot be read")?;
    if entry.seq != seq || entry.epoch != in_force {
        return Err("it says it is another entry".into());
    }
    // The vault's name vouches for the maker's keys, which `fault` checks with it; the log vouches for all the others.
    let author = if seq == 1 { entry.admit.as_ref() } else { roster.member(&entry.device) };
    let author = author.filter(|m| m.until.is_none()).ok_or("its device is not in the vault")?;
    if !opened.is_by(author) {
        return Err("its signature is wrong".into());
    }
    // Only a device of the vault writes this, and only after other entries than those read here.
    if entry.prev != prev {
        return Err(if seq == 1 { "it is not a first entry".into() } else { SyncError::WentBack.into() });
    }
    match fault(&entry, vault).or_else(|| misfit(&entry, roster)) {
        Some(why) => Err(why.into()),
        None => Ok(entry),
    }
}

/// What makes an entry void whatever the members of the vault are.
pub(super) fn fault(entry: &Entry, vault: &VaultId) -> Option<&'static str> {
    if entry.files.len() > MOST_FILES {
        return Some("it has too many files");
    }
    let mut paths = HashSet::new();
    // Both would change the same file, and the order would decide.
    if !entry.files.iter().all(|file| !file.path.is_root() && paths.insert(&file.path)) {
        return Some("it names a file twice, or the vault itself");
    }
    if entry.seq == 1 && !is_genesis(entry, vault) {
        return Some("it is not the first entry of this vault");
    }
    match (&entry.admit, &entry.revoke) {
        // The new device would have no key.
        (Some(_), Some(_)) => Some("it lets a device in and takes one off"),
        (Some(member), _) if !is_whole(member, entry.seq) => Some("the device it lets in is not one"),
        // One that leaves would know the new key.
        (_, Some(revoke)) if revoke.device == entry.device => Some("its device takes itself off"),
        (_, Some(revoke)) if entry.epoch.checked_add(1) != Some(revoke.epoch) => Some("its new key is not the next"),
        _ => None,
    }
}

/// The device that wrote it, and no other, is let in, and the vault has the name these keys give it.
fn is_genesis(entry: &Entry, vault: &VaultId) -> bool {
    let (Some(salt), Some(maker)) = (&entry.salt, &entry.admit) else { return false };
    entry.epoch == 1 && maker.id == entry.device && vault_id(&maker.sign, &maker.kem, salt) == *vault
}

/// A device the others can check and give keys to.
fn is_whole(member: &Member, seq: u64) -> bool {
    is_itself(member)
        && member.since == seq
        && member.until.is_none()
        && sign::PublicKey::from_base64(&member.sign).is_some()
        && kem::PublicKey::from_base64(&member.kem).is_some()
}

/// What makes an entry void in the vault as it is before it.
fn misfit(entry: &Entry, roster: &Roster) -> Option<&'static str> {
    if entry.admit.as_ref().is_some_and(|member| roster.active(&member.id)) {
        return Some("the device it lets in is in already");
    }
    let revoke = entry.revoke.as_ref()?;
    if !roster.active(&revoke.device) {
        return Some("the device it takes off is not in the vault");
    }
    (!reaches_all(revoke, roster)).then_some("its new key is not for every device that stays")
}

/// Each device that stays has the new key, once, and no other device has. One forgotten would be shut out by a mistake.
fn reaches_all(revoke: &Revoke, roster: &Roster) -> bool {
    let stays = roster.members.iter().filter(|m| m.until.is_none() && m.id != revoke.device);
    let (mut stay, mut given): (Vec<_>, Vec<_>) =
        (stays.map(|m| m.id).collect(), revoke.keys.iter().map(|k| k.to).collect());
    stay.sort();
    given.sort();
    stay == given
}
