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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guest {
    pub name: String,
    pub number: String,
    member: Member,
}

impl Engine {
    pub fn invite(&self, place: Place, access: Option<(String, String)>) -> Result<Invitation, SyncError> {
        let doors = self.doors();
        Invitation::new(place, self.secrets(), self.me(), access, &*doors.clock, &*doors.chance)
    }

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
        let guest = chosen().get_or_insert(guest).clone();
        self.tell_nonce(invitation, &held.nonce).await?;
        Ok(Some(guest))
    }

    async fn tell_nonce(&self, invitation: &Invitation, nonce: &Nonce) -> Result<(), SyncError> {
        self.doors().bucket.create(&invitation.object("nonce"), nonce.to_vec()).await?;
        Ok(())
    }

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
        self.try_write_snapshot().await;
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
        doors.bucket.create(&invitation.object("grant"), sealed).await?;
        Ok(())
    }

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
            if self.append(Vec::new(), None, Some(Revoke { device, epoch, keys })).await? {
                self.try_write_snapshot().await;
                return Ok(());
            }
        }
    }
}
