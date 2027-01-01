//! The first entry of a new vault.

use logic::lang::tr;

use super::Doors;
use crate::{
    crypto::identity::{Identity, Seeds},
    doors::Created,
    error::SyncError,
    log::{self, Entry},
    model::{Hash, Secrets},
};

/// Makes a vault in the bucket, with this device as its only member. The keys are kept first: without them, what is in
/// the bucket could never be read.
pub async fn begin(doors: &Doors, name: &str, access_key: &str, secret_key: &str) -> Result<Secrets, SyncError> {
    let chance = |e: std::io::Error| SyncError::Keys(e.to_string());
    let identity = Seeds::new(&*doors.chance).map_err(chance)?;
    let (mut salt, mut key) = (Hash::default(), [0; 32]);
    doors.chance.fill(&mut salt.0).map_err(chance)?;
    doors.chance.fill(&mut key).map_err(chance)?;
    let me = Identity::of(&identity);
    let member = me.member(name, 1);
    let vault = log::vault_id(&member.sign, &member.kem, &salt);
    let secrets = Secrets {
        vault,
        identity,
        keys: vec![(1, key)],
        trusted: vec![me.id],
        access_key: access_key.to_owned(),
        secret_key: secret_key.to_owned(),
    };
    doors.keys.keep(&secrets).map_err(SyncError::Keys)?;
    let entry = Entry {
        seq: 1,
        prev: Hash::default(),
        epoch: 1,
        device: me.id,
        at: doors.clock.now_ms(),
        salt: Some(salt),
        files: Vec::new(),
        admit: Some(member),
        revoke: None,
        more: Default::default(),
    };
    let bytes = log::write(&entry, &secrets, &me, &*doors.chance)?;
    match doors.bucket.create(&log::key(&vault, 1), bytes).await? {
        Created::New => Ok(secrets),
        Created::Taken => Err(SyncError::Damaged(tr("this vault exists already", "ce coffre existe déjà").to_owned())),
    }
}
