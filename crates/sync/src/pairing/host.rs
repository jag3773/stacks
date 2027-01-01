//! The side of a device that is in: it lets others in, and takes them off.

use std::sync::PoisonError;

use base64::{Engine as _, prelude::BASE64_STANDARD};
use logic::lang::tr;
use zeroize::Zeroizing;

use super::{Answer, Ask, Grant, Invitation, MOST, Nonce, too_old};
use crate::{
    bucket::s3::Place,
    crypto::{identity::device_id, kem, seal::Purpose, sign},
    engine::{Engine, rotation},
    error::SyncError,
    log::{Revoke, Wrapped},
    model::{DeviceId, Member},
};

/// A device that answered an invitation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub name: String,
    /// What its screen must show too, before its user says yes.
    pub number: String,
    member: Member,
}

impl Engine {
    pub fn invite(&self, place: Place, access: Option<(String, String)>) -> Result<Invitation, SyncError> {
        let doors = self.doors();
        Invitation::new(place, self.secrets(), self.me(), access, &*doors.clock, &*doors.chance)
    }

    /// The device that answered, if one did. The first one read is the only one this invitation can let in.
    pub async fn asked(&self, invitation: &Invitation) -> Result<Option<Guest>, SyncError> {
        let doors = self.doors();
        let Some(held) = &invitation.held else {
            return Err(SyncError::Pairing(tr(
                "this pairing code was made by another device",
                "ce code a été fait par un autre appareil",
            )));
        };
        let chosen = || held.guest.lock().unwrap_or_else(PoisonError::into_inner);
        let already = chosen().clone();
        if let Some(guest) = already {
            self.tell_nonce(invitation, &held.nonce).await?;
            return Ok(Some(guest));
        }
        let Some(sealed) = doors.bucket.read(&invitation.object("ask"), None, MOST).await? else {
            return if invitation.is_over(&*doors.clock) { Err(too_old()) } else { Ok(None) };
        };
        let json = invitation.key(Purpose::Ask).open(&invitation.id.0, &sealed);
        let ask = json.and_then(|json| serde_json::from_slice::<Ask>(&json).ok());
        let whole = |ask: &Ask| {
            sign::PublicKey::from_base64(&ask.sign).is_some() && kem::PublicKey::from_base64(&ask.kem).is_some()
        };
        let Some(Ask { name, sign, kem }) = ask.filter(whole) else {
            return Err(SyncError::Damaged(invitation.object("ask")));
        };
        let id = device_id(&sign, &kem);
        let member = Member { id, name: name.clone(), sign, kem, since: 0, until: None };
        let guest = Guest { name, number: invitation.number(&held.nonce, &id), member };
        // Chosen first, and told after: once the nonce is out, keys that give a number can be looked for.
        let guest = chosen().get_or_insert(guest).clone();
        self.tell_nonce(invitation, &held.nonce).await?;
        Ok(Some(guest))
    }

    async fn tell_nonce(&self, invitation: &Invitation, nonce: &Nonce) -> Result<(), SyncError> {
        // Taken: it was told before, or someone put another, which the guest refuses.
        self.doors().bucket.create(&invitation.object("nonce"), nonce.to_vec()).await?;
        Ok(())
    }

    /// Lets a device in, once its user compared the numbers. Done again after being cut short, it ends the work.
    pub async fn admit(&mut self, invitation: &Invitation, guest: &Guest) -> Result<(), SyncError> {
        if invitation.is_over(&*self.doors().clock) {
            return Err(too_old());
        }
        let id = guest.member.id;
        loop {
            self.catch_up().await?;
            if self.saved().roster.active(&id) {
                break;
            }
            let member = Member { since: self.saved().head.seq + 1, ..guest.member.clone() };
            if self.append(Vec::new(), Some(member), None).await? {
                break;
            }
        }
        // The new device starts from here, and need not read the whole log.
        self.shorten().await;
        let failed = |e: std::io::Error| SyncError::Keys(e.to_string());
        let to = kem::PublicKey::from_base64(&guest.member.kem).ok_or(SyncError::Keys(String::new()))?;
        let (doors, mut keys) = (self.doors(), Vec::new());
        for (epoch, key) in &self.secrets().keys {
            keys.push((*epoch, kem::wrap(&to, &*doors.chance, &invitation.context(*epoch), key).map_err(failed)?));
        }
        let mine = self.identity().member("", 0);
        let json = |e: serde_json::Error| SyncError::Keys(e.to_string());
        let body = serde_json::to_string(&Grant { sign: mine.sign, kem: mine.kem, keys }).map_err(json)?;
        let signature = BASE64_STANDARD.encode(self.identity().sign.sign(&invitation.signed(&body)));
        let answer = serde_json::to_vec(&Answer { body, signature }).map_err(json)?;
        let key = invitation.key(Purpose::Grant);
        let sealed = key.seal(&*doors.chance, &invitation.id.0, &answer).map_err(failed)?;
        // Taken: this was done before.
        doors.bucket.create(&invitation.object("grant"), sealed).await?;
        Ok(())
    }

    /// Takes a device off: a new vault key is made, and given to all the others. What the device read already it keeps;
    /// its access to the bucket must be taken away at the provider's.
    pub async fn revoke(&mut self, device: DeviceId) -> Result<(), SyncError> {
        if device == self.me() {
            return Err(SyncError::Pairing(tr(
                "this device cannot take itself off: do it from another",
                "cet appareil ne peut pas se retirer lui-même : faites-le depuis un autre",
            )));
        }
        let failed = |e: std::io::Error| SyncError::Keys(e.to_string());
        loop {
            self.catch_up().await?;
            let roster = self.saved().roster.clone();
            if !roster.active(&device) {
                return Ok(());
            }
            let (doors, epoch) = (self.doors(), roster.epoch + 1);
            let mut key = Zeroizing::new([0; 32]);
            doors.chance.fill(&mut *key).map_err(failed)?;
            let (context, mut keys) = (rotation(&self.secrets().vault, epoch), Vec::new());
            for member in roster.members.iter().filter(|m| m.until.is_none() && m.id != device) {
                let to = kem::PublicKey::from_base64(&member.kem).ok_or(SyncError::Keys(member.name.clone()))?;
                let key = kem::wrap(&to, &*doors.chance, &context, &key).map_err(failed)?;
                keys.push(Wrapped { to: member.id, key });
            }
            // This device reads its own new key from the entry, as the others do: one way to learn it, and none to be
            // left with a key nobody has.
            if self.append(Vec::new(), None, Some(Revoke { device, epoch, keys })).await? {
                self.shorten().await;
                return Ok(());
            }
        }
    }
}
