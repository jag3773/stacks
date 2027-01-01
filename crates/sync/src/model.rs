//! The values the whole crate speaks of: versions of files, where their pieces are, and what is known of each path.

use std::{collections::BTreeMap, fmt};

use logic::path::VaultPath;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// The number of a vault key. It grows by one each time a device is taken off.
pub type Epoch = u32;

/// A SHA-256. Written in hexadecimal.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Hash(pub [u8; 32]);

/// The name of an object that holds contents: chance, so that it says nothing. Written in hexadecimal.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ObjectName(pub [u8; 16]);

/// A vault's name in its bucket: the SHA-256 of the keys of the device that made it and of a random number. Who knows
/// it can check the whole log from its first entry.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VaultId(pub Hash);

/// A device: the SHA-256 of its public keys.
pub type DeviceId = Hash;

macro_rules! hexadecimal {
    ($name:ident) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }

        impl std::str::FromStr for $name {
            type Err = &'static str;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                let mut bytes = Self::default();
                // Two digits a byte, and nothing else: `from_str_radix` alone would take a sign.
                if s.len() != 2 * bytes.0.len() || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("not a hexadecimal name of this length");
                }
                for (i, byte) in bytes.0.iter_mut().enumerate() {
                    *byte = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| "not hexadecimal")?;
                }
                Ok(bytes)
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                String::deserialize(d)?.parse().map_err(D::Error::custom)
            }
        }
    };
}

hexadecimal!(Hash);
hexadecimal!(ObjectName);

impl fmt::Display for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl fmt::Debug for VaultId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A piece of a file, sealed by itself: a phone reads one without the rest of its object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    /// The SHA-256 of its clear bytes.
    pub id: Hash,
    /// The object that holds it, from byte `at`, over `len` sealed bytes.
    pub object: ObjectName,
    pub at: u64,
    pub len: u32,
    /// The key it is sealed under.
    pub epoch: Epoch,
}

/// What a file held at one moment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    /// The SHA-256 of the whole.
    pub hash: Hash,
    pub size: u64,
    /// When it was last written, in milliseconds since 1970.
    pub mtime: i64,
    /// Its pieces, in order. None for an empty file.
    pub pieces: Vec<Piece>,
}

/// How a file looked on the disk when its content was last read: another look means it may have changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub size: u64,
    pub mtime_ns: i64,
    /// The file itself, where the system says: a program that replaces it makes a new one.
    pub inode: u64,
}

/// The file in the folder, as last read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub look: Look,
    pub hash: Hash,
    /// Read long enough after it was written: the same look then means the same content. Otherwise it is read again.
    pub settled: bool,
}

/// The newest the log says of a path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    /// `None`: deleted.
    pub version: Option<Version>,
    /// What a deleted file held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Hash>,
    pub seq: u64,
    pub device: DeviceId,
    /// When that device wrote it, in milliseconds since 1970, by its own clock.
    pub at: i64,
}

/// What is known of one path. A file this device leaves out has one too: a phone lists and finds what it does not hold.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// `None`: not in the folder when last looked at.
    pub local: Option<Local>,
    /// The version the folder and the log last had in common: the base of a merge. Without it, a file missing here was
    /// never here, and is not a deletion.
    pub agreed: Option<Version>,
    pub remote: Option<Remote>,
    /// Left out by the rules when last judged. A file missing then is never a deletion, now or once the rules change.
    pub left_out: bool,
    /// The deletion in `remote` was carried out here, or came from here. A file that has this path since is a new one,
    /// even if it holds what was deleted: its user took it back from the trash.
    #[serde(default)]
    pub buried: bool,
}

impl Row {
    pub fn is_empty(&self) -> bool {
        *self == Row::default()
    }

    /// The version the log has now, unless it was deleted or never there.
    pub fn there(&self) -> Option<&Version> {
        self.remote.as_ref()?.version.as_ref()
    }
}

/// How far the log was read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    /// The number of the last entry read; 0 before the first.
    pub seq: u64,
    /// The SHA-256 of that object as it is in the bucket. The next one names it, so that none can be changed or dropped.
    pub chain: Hash,
}

/// A device of the vault.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: DeviceId,
    /// As its user calls it: shown, and written in the names of conflict copies.
    pub name: String,
    /// `crypto::sign::PublicKey`, in base64.
    pub sign: String,
    /// `crypto::kem::PublicKey`, in base64.
    pub kem: String,
    /// The entry that let it in.
    pub since: u64,
    /// The entry that took it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

/// The devices of the vault after some entry, those taken off included, and the key in use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roster {
    pub epoch: Epoch,
    pub members: Vec<Member>,
}

impl Roster {
    pub fn member(&self, id: &DeviceId) -> Option<&Member> {
        self.members.iter().find(|m| m.id == *id)
    }

    /// May write entries and receive keys now.
    pub fn active(&self, id: &DeviceId) -> bool {
        self.member(id).is_some_and(|m| m.until.is_none())
    }
}

/// An entry this device tried to put in the log. An answer can be lost on the way, and the entry be there all the same:
/// when it is read back, it is known as ours, and as what the folder held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub seq: u64,
    /// The SHA-256 of the sealed object.
    pub object: Hash,
}

/// Everything a device remembers between two runs. It can be lost: the folder and the log are read again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub head: Head,
    pub roster: Roster,
    pub rows: BTreeMap<VaultPath, Row>,
    pub claims: Vec<Claim>,
    /// Pieces sent to the bucket that no entry names yet: an upload cut short goes on from there.
    pub sent: Vec<Piece>,
}

/// What changed in `Saved`, to write down in one step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub head: Option<Head>,
    pub roster: Option<Roster>,
    /// The new row of each path; an empty one is forgotten.
    pub rows: Vec<(VaultPath, Row)>,
    pub claims: Option<Vec<Claim>>,
    pub sent: Vec<Piece>,
    /// Forgets every piece of `sent` known before, then adds those above.
    pub clear_sent: bool,
}

/// What a device must keep secret, and cannot make again. It lives in the keychain, or in a file only its user reads.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Secrets {
    #[zeroize(skip)]
    pub vault: VaultId,
    /// `crypto::identity::Identity`, as its seeds.
    pub identity: crate::crypto::identity::Seeds,
    /// The vault keys by number, oldest first: old contents stay sealed under the key of their time.
    pub keys: Vec<(Epoch, [u8; 32])>,
    /// Devices whose word is taken for a snapshot: this one, the one that let it in, and those met in the log since.
    #[zeroize(skip)]
    pub trusted: Vec<DeviceId>,
    pub access_key: String,
    pub secret_key: String,
}

impl fmt::Debug for Secrets {
    /// Never the keys: an error message or a log could carry them away.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Secrets").field("vault", &self.vault).finish_non_exhaustive()
    }
}

impl Secrets {
    pub fn key(&self, epoch: Epoch) -> Option<&[u8; 32]> {
        self.keys.iter().find(|(n, _)| *n == epoch).map(|(_, key)| key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_read_as_it_is_written_and_nothing_else_is() {
        let hash = Hash(std::array::from_fn(|i| i as u8 * 7));
        assert_eq!(hash.to_string().parse::<Hash>(), Ok(hash));
        assert_eq!(serde_json::from_str::<Hash>(&serde_json::to_string(&hash).unwrap()).unwrap(), hash);
        let long = "ab".repeat(33);
        for bad in ["", "ab", &"g".repeat(64), &"+1".repeat(32), &"é".repeat(32), &long] {
            assert!(bad.parse::<Hash>().is_err(), "{bad}");
        }
    }
}
