use std::{collections::BTreeMap, fmt};

use logic::path::VaultPath;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub type Epoch = u32;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Hash(pub [u8; 32]);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ObjectName(pub [u8; 16]);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VaultId(pub Hash);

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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub id: Hash,
    pub object: ObjectName,
    pub at: u64,
    pub len: u32,
    pub epoch: Epoch,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub hash: Hash,
    pub size: u64,
    pub mtime: i64,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look {
    pub size: u64,
    pub mtime_ns: i64,
    pub inode: u64,
    #[serde(default)]
    pub changed_ns: i64,
}

impl Look {
    pub fn is_same_file(&self, other: &Look) -> bool {
        *self == Look { changed_ns: self.changed_ns, ..*other }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Local {
    pub look: Look,
    pub hash: Hash,
    pub settled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Remote {
    pub version: Option<Version>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<Hash>,
    pub seq: u64,
    pub device: DeviceId,
    pub at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub local: Option<Local>,
    pub agreed: Option<Version>,
    pub remote: Option<Remote>,
    pub left_out: bool,
    #[serde(default)]
    pub buried: bool,
}

impl Row {
    pub fn is_empty(&self) -> bool {
        *self == Row::default()
    }

    pub fn there(&self) -> Option<&Version> {
        self.remote.as_ref()?.version.as_ref()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Head {
    pub seq: u64,
    pub chain: Hash,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    pub id: DeviceId,
    pub name: String,
    pub sign: String,
    pub kem: String,
    pub since: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roster {
    pub epoch: Epoch,
    pub members: Vec<Member>,
}

impl Roster {
    pub fn member(&self, id: &DeviceId) -> Option<&Member> {
        self.members.iter().find(|m| m.id == *id)
    }

    pub fn active(&self, id: &DeviceId) -> bool {
        self.member(id).is_some_and(|m| m.until.is_none())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Claim {
    pub seq: u64,
    pub object: Hash,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub head: Head,
    pub roster: Roster,
    pub rows: BTreeMap<VaultPath, Row>,
    pub claims: Vec<Claim>,
    pub sent: Vec<Piece>,
    pub newcomer: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub head: Option<Head>,
    pub roster: Option<Roster>,
    pub rows: Vec<(VaultPath, Row)>,
    pub claims: Option<Vec<Claim>>,
    pub sent: Vec<Piece>,
    pub clear_sent: bool,
    pub newcomer: Option<bool>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Secrets {
    #[zeroize(skip)]
    pub vault: VaultId,
    pub identity: crate::crypto::identity::Seeds,
    pub keys: Vec<(Epoch, [u8; 32])>,
    #[zeroize(skip)]
    pub trusted: Vec<DeviceId>,
    pub access_key: String,
    pub secret_key: String,
}

impl fmt::Debug for Secrets {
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
