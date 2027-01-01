//! How a device joins. One that is in makes an invitation: a short text, to paste, photograph or carry as a file, good
//! once and for a few minutes. It opens the bucket but holds no vault key. The new device answers with its public keys;
//! both screens show the same number; and the keys are then wrapped for that device alone.
//!
//! The two meet only in the bucket: `pair/<id>/ask`, then `pair/<id>/nonce`, then `pair/<id>/grant`. The first and the
//! last are sealed under a secret that is only in the invitation, so the owner of the bucket can neither read them nor
//! answer in the place of a device.
//!
//! Six digits are few: whoever saw the code could try keys until theirs gave the number of the user's own device. So the
//! number depends on a nonce the host keeps until it has chosen, for good, the device that asked. The invitation's id is
//! the nonce's hash, and no other nonce fits it. Someone in the middle has one try in a million.

mod guest;
mod host;

use std::sync::{Arc, Mutex};

use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD};
use logic::lang::tr;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

pub use guest::Joining;
pub use host::Guest;

use crate::{
    bucket::s3::Place,
    crypto::seal::{Key, Purpose, sha256},
    doors::{Chance, Clock},
    error::SyncError,
    model::{DeviceId, Epoch, ObjectName, Secrets, VaultId},
};

/// How long an invitation is good for.
pub const GOOD_MS: i64 = 10 * 60 * 1000;
/// Clocks differ: a new device tolerates this much before it calls an invitation too old.
const CLOCKS_MS: i64 = 5 * 60 * 1000;
const HEAD: &str = "stacks1:";
/// The most an answer weighs: public keys and wrapped ones, no more.
const MOST: u64 = 1 << 20;

/// What the new device is given. It opens the bucket: whoever reads it can spoil what is there, though not read it.
#[derive(Clone, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Invitation {
    #[zeroize(skip)]
    pub place: Place,
    #[zeroize(skip)]
    pub vault: VaultId,
    pub access_key: String,
    pub secret_key: String,
    /// The hash of the nonce.
    #[zeroize(skip)]
    id: ObjectName,
    secret: [u8; 32],
    #[zeroize(skip)]
    until: i64,
    /// The device that invites: nobody else's answer is taken.
    #[zeroize(skip)]
    host: DeviceId,
    /// What the device that made it keeps to itself. Clones share it.
    #[serde(skip)]
    #[zeroize(skip)]
    held: Option<Arc<Held>>,
}

struct Held {
    nonce: Nonce,
    /// The one device this invitation can let in, chosen before the nonce is told.
    guest: Mutex<Option<Guest>>,
}

type Nonce = [u8; 32];

impl Invitation {
    /// `access` is the key pair given to the new device; the inviter's own if `None`.
    pub fn new(
        place: Place,
        secrets: &Secrets,
        host: DeviceId,
        access: Option<(String, String)>,
        clock: &dyn Clock,
        chance: &dyn Chance,
    ) -> Result<Invitation, SyncError> {
        let (mut nonce, mut secret) = ([0; 32], [0; 32]);
        let filled = chance.fill(&mut nonce).and_then(|()| chance.fill(&mut secret));
        filled.map_err(|e| SyncError::Keys(e.to_string()))?;
        let (access_key, secret_key) = access.unwrap_or((secrets.access_key.clone(), secrets.secret_key.clone()));
        let until = clock.now_ms() + GOOD_MS;
        let (id, held) = (named(&nonce), Some(Arc::new(Held { nonce, guest: Mutex::new(None) })));
        Ok(Invitation { place, vault: secrets.vault, access_key, secret_key, id, secret, until, host, held })
    }

    /// One line of text, with no character a shell or a chat would change.
    pub fn to_text(&self) -> Result<String, SyncError> {
        let json = serde_json::to_vec(self).map_err(|e| SyncError::Keys(e.to_string()))?;
        Ok(format!("{HEAD}{}", BASE64_URL_SAFE_NO_PAD.encode(json)))
    }

    pub fn parse(text: &str, clock: &dyn Clock) -> Result<Invitation, SyncError> {
        let wrong = SyncError::Pairing(tr("this is not a pairing code", "ceci n'est pas un code d'association"));
        // A chat or a mail may have cut the line.
        let text: String = text.split_whitespace().collect();
        let json = text.strip_prefix(HEAD).and_then(|t| BASE64_URL_SAFE_NO_PAD.decode(t).ok());
        let Some(invitation) = json.and_then(|j| serde_json::from_slice::<Invitation>(&j).ok()) else {
            return Err(wrong);
        };
        if clock.now_ms() > invitation.until + CLOCKS_MS { Err(too_old()) } else { Ok(invitation) }
    }

    pub fn is_over(&self, clock: &dyn Clock) -> bool {
        clock.now_ms() > self.until
    }

    fn object(&self, name: &str) -> String {
        format!("stacks/{}/pair/{}/{name}", self.vault, self.id)
    }

    fn key(&self, purpose: Purpose) -> Key {
        Key::derive(&self.secret, &self.vault, purpose)
    }

    /// What the two screens show. Another device that had used the invitation first would show another number.
    fn number(&self, nonce: &Nonce, guest: &DeviceId) -> String {
        let all = [b"stacks sync v1 number".as_slice(), &self.vault.0.0, nonce, &self.host.0, &guest.0].concat();
        let hash = sha256(&all).0;
        let n = u32::from_le_bytes([hash[0], hash[1], hash[2], hash[3]]) % 1_000_000;
        format!("{:03} {:03}", n / 1000, n % 1000)
    }

    /// What a wrapped vault key is bound to.
    fn context(&self, epoch: Epoch) -> Vec<u8> {
        [b"stacks sync v1 grant".as_slice(), &self.vault.0.0, &self.id.0, &epoch.to_le_bytes()].concat()
    }

    /// What the host signs.
    fn signed(&self, grant: &str) -> Vec<u8> {
        let all = sha256(grant.as_bytes()).0;
        [b"stacks sync v1 granted".as_slice(), &self.vault.0.0, &self.id.0, &all].concat()
    }
}

/// Half of the hash keeps the code short, and is enough: another nonce of the same name takes 2^128 tries, in the ten
/// minutes the code is good for.
fn named(nonce: &Nonce) -> ObjectName {
    let hash = sha256(&[b"stacks sync v1 nonce".as_slice(), nonce].concat());
    ObjectName(std::array::from_fn(|i| hash.0[i]))
}

fn too_old() -> SyncError {
    SyncError::Pairing(tr("this pairing code is too old: make another", "ce code est trop ancien : faites-en un autre"))
}

/// What the new device says of itself.
#[derive(Serialize, Deserialize)]
struct Ask {
    name: String,
    sign: String,
    kem: String,
}

/// What the host answers: `body` is a `Grant` in JSON, signed as it is.
#[derive(Serialize, Deserialize)]
struct Answer {
    body: String,
    signature: String,
}

#[derive(Serialize, Deserialize)]
struct Grant {
    sign: String,
    kem: String,
    /// The vault keys by number, wrapped for the new device.
    keys: Vec<(Epoch, String)>,
}
