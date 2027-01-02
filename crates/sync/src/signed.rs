use std::io::{Read, Write};

use flate2::{Compression, bufread::DeflateDecoder, write::DeflateEncoder};
use serde::Serialize;

use crate::{
    crypto::{
        identity::{Identity, device_id},
        seal::{Key, Purpose, sha256},
        sign,
    },
    doors::Chance,
    error::{BucketError, SyncError},
    model::{Epoch, Member, VaultId},
};

const MAGIC: &[u8] = b"STKS";
const VERSION: u8 = 1;
const HEADER: usize = MAGIC.len() + 1 + size_of::<Epoch>();

pub(crate) struct Kind {
    label: &'static [u8],
    purpose: Purpose,
    most: u64,
}

pub(crate) const ENTRY: Kind = Kind { label: b"stacks sync v1 log", purpose: Purpose::Log, most: 64 << 20 };
pub(crate) const SNAPSHOT: Kind =
    Kind { label: b"stacks sync v1 snapshot", purpose: Purpose::Snapshot, most: 512 << 20 };

pub(crate) struct Spot<'a> {
    pub kind: &'a Kind,
    pub vault: &'a VaultId,
    pub seq: u64,
}

pub(crate) struct Opened {
    pub json: Vec<u8>,
    message: Vec<u8>,
    signature: Vec<u8>,
}

impl Opened {
    pub fn is_by(&self, member: &Member) -> bool {
        sign::PublicKey::from_base64(&member.sign).is_some_and(|key| key.verify(&self.message, &self.signature))
    }
}

pub(crate) fn epoch(bytes: &[u8]) -> Result<Option<Epoch>, SyncError> {
    let Some((version, rest)) = bytes.strip_prefix(MAGIC).and_then(<[u8]>::split_first) else { return Ok(None) };
    if *version > VERSION {
        return Err(SyncError::TooNew);
    }
    Ok(rest.first_chunk().filter(|_| *version == VERSION).map(|number| Epoch::from_le_bytes(*number)))
}

pub(crate) fn is_itself(member: &Member) -> bool {
    member.id == device_id(&member.sign, &member.kem)
}

impl Spot<'_> {
    pub fn write(
        &self,
        value: &impl Serialize,
        key: (Epoch, &[u8; 32]),
        id: &Identity,
        chance: &dyn Chance,
    ) -> Result<Vec<u8>, SyncError> {
        let json = serde_json::to_vec(value).map_err(|e| SyncError::Damaged(e.to_string()))?;
        if json.len() as u64 > self.kind.most {
            return Err(BucketError::TooLarge.into());
        }
        let packed = deflate(&json).map_err(|e| SyncError::Damaged(e.to_string()))?;
        self.write_packed(&packed, key, id, chance)
    }

    pub fn write_packed(
        &self,
        packed: &[u8],
        key: (Epoch, &[u8; 32]),
        id: &Identity,
        chance: &dyn Chance,
    ) -> Result<Vec<u8>, SyncError> {
        let signature = id.sign.sign(&self.message(packed));
        self.seal(&body(packed, &signature), key, chance)
    }

    fn seal(
        &self,
        body: &[u8],
        (epoch, secret): (Epoch, &[u8; 32]),
        chance: &dyn Chance,
    ) -> Result<Vec<u8>, SyncError> {
        let header = [MAGIC, &[VERSION], &epoch.to_le_bytes()].concat();
        let key = Key::derive(secret, self.vault, self.kind.purpose);
        let sealed = key.seal(chance, &self.place(&header), body).map_err(|e| SyncError::Keys(e.to_string()))?;
        Ok([header, sealed].concat())
    }

    pub fn open(&self, bytes: &[u8], secret: &[u8; 32]) -> Option<Opened> {
        let (header, sealed) = bytes.split_at_checked(HEADER)?;
        let body = Key::derive(secret, self.vault, self.kind.purpose).open(&self.place(header), sealed)?;
        let (length, rest) = body.split_first_chunk()?;
        let (packed, signature) = rest.split_at_checked(u32::from_le_bytes(*length).try_into().ok()?)?;
        let json = inflate(packed, self.kind.most)?;
        Some(Opened { json, message: self.message(packed), signature: signature.to_vec() })
    }

    fn place(&self, header: &[u8]) -> Vec<u8> {
        [header, &self.seq.to_le_bytes()].concat()
    }

    fn message(&self, packed: &[u8]) -> Vec<u8> {
        [self.kind.label, &self.vault.0.0, &self.seq.to_le_bytes(), &sha256(packed).0].concat()
    }
}

fn body(packed: &[u8], signature: &[u8]) -> Vec<u8> {
    [&(packed.len() as u32).to_le_bytes(), packed, signature].concat()
}

fn deflate(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes)?;
    encoder.finish()
}

fn inflate(packed: &[u8], most: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    DeflateDecoder::new(packed).take(most + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

pub(crate) mod path {
    use logic::path::VaultPath;
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(path: &VaultPath, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(path.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<VaultPath, D::Error> {
        let text = String::deserialize(d)?;
        let path = VaultPath::new(&text).map_err(D::Error::custom)?;
        if path.as_str() == text && !path.is_root() { Ok(path) } else { Err(D::Error::custom("not a path as written")) }
    }
}

#[cfg(test)]
mod tests;
