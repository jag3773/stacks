//! The side of the device that joins.

use base64::{Engine as _, prelude::BASE64_STANDARD};
use logic::lang::tr;

use super::{Answer, Ask, Grant, Invitation, MOST, named, too_old};
use crate::{
    crypto::{
        identity::{Identity, Seeds, device_id},
        seal::Purpose,
        sign::PublicKey,
    },
    doors::{Bucket, Chance, Clock, Created},
    error::SyncError,
    model::Secrets,
};

/// A device that used an invitation, and waits to be let in.
pub struct Joining {
    invitation: Invitation,
    seeds: Seeds,
    me: Identity,
}

impl Joining {
    /// Answers the invitation. It is used then, even if nothing more comes of it.
    pub async fn ask(
        invitation: Invitation,
        name: &str,
        bucket: &dyn Bucket,
        chance: &dyn Chance,
    ) -> Result<Joining, SyncError> {
        let keys = |e: std::io::Error| SyncError::Keys(e.to_string());
        let seeds = Seeds::new(chance).map_err(keys)?;
        let me = Identity::of(&seeds);
        let member = me.member(name, 0);
        let ask = Ask { name: member.name, sign: member.sign, kem: member.kem };
        let json = serde_json::to_vec(&ask).map_err(|e| SyncError::Keys(e.to_string()))?;
        let sealed = invitation.key(Purpose::Ask).seal(chance, &invitation.id.0, &json).map_err(keys)?;
        match bucket.create(&invitation.object("ask"), sealed).await? {
            Created::New => Ok(Joining { invitation, seeds, me }),
            Created::Taken => Err(SyncError::Pairing(tr(
                "this pairing code was used already: make another, and remove any device you do not know",
                "ce code a déjà servi : faites-en un autre, et retirez tout appareil que vous ne connaissez pas",
            ))),
        }
    }

    /// The number the other device must show too, once it saw this one; `None` until then.
    pub async fn number(&self, bucket: &dyn Bucket, clock: &dyn Clock) -> Result<Option<String>, SyncError> {
        let name = self.invitation.object("nonce");
        let Some(bytes) = bucket.read(&name, None, MOST).await? else {
            return if self.invitation.is_over(clock) { Err(too_old()) } else { Ok(None) };
        };
        let nonce = bytes.try_into().ok().filter(|nonce| named(nonce) == self.invitation.id);
        let nonce = nonce.ok_or(SyncError::Damaged(name))?;
        Ok(Some(self.invitation.number(&nonce, &self.me.id)))
    }

    /// The keys, once the other device let this one in; `None` until then.
    pub async fn granted(&self, bucket: &dyn Bucket, clock: &dyn Clock) -> Result<Option<Secrets>, SyncError> {
        let Some(sealed) = bucket.read(&self.invitation.object("grant"), None, MOST).await? else {
            return if self.invitation.is_over(clock) { Err(too_old()) } else { Ok(None) };
        };
        self.open(&sealed).map(Some).ok_or_else(|| SyncError::Damaged(self.invitation.object("grant")))
    }

    fn open(&self, sealed: &[u8]) -> Option<Secrets> {
        let invitation = &self.invitation;
        let json = invitation.key(Purpose::Grant).open(&invitation.id.0, sealed)?;
        let answer: Answer = serde_json::from_slice(&json).ok()?;
        let grant: Grant = serde_json::from_str(&answer.body).ok()?;
        // The invitation names the device that made it: another's word, even signed, is worth nothing.
        let signature = BASE64_STANDARD.decode(&answer.signature).ok()?;
        let signer = PublicKey::from_base64(&grant.sign)?;
        if device_id(&grant.sign, &grant.kem) != invitation.host
            || !signer.verify(&invitation.signed(&answer.body), &signature)
        {
            return None;
        }
        let keys = grant
            .keys
            .iter()
            .map(|(epoch, wrapped)| self.me.kem.unwrap(&invitation.context(*epoch), wrapped).map(|key| (*epoch, *key)));
        Some(Secrets {
            vault: invitation.vault,
            identity: self.seeds.clone(),
            keys: keys.collect::<Option<_>>()?,
            trusted: vec![self.me.id, invitation.host],
            access_key: invitation.access_key.clone(),
            secret_key: invitation.secret_key.clone(),
        })
    }

    /// Removes what the two devices said to each other. To do once the keys are kept.
    pub async fn clear(&self, bucket: &dyn Bucket) -> Result<(), SyncError> {
        bucket.delete(&self.invitation.object("grant")).await?;
        bucket.delete(&self.invitation.object("nonce")).await?;
        // The question stays: as long as it is there, the invitation is used.
        Ok(())
    }
}
