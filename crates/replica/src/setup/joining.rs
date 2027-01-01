//! Joins a vault another device lets this one in.

use std::{
    fs::File,
    sync::{Arc, Mutex, PoisonError},
};

use futures::executor::block_on;
use sync::{
    SyncError,
    bucket::s3::Place,
    doors::{Bucket, KeyStore},
    pairing::{Invitation, Joining},
};

use super::{Stop, Wish, bucket, keys, new_here, places::apart, settle};
use crate::{SystemChance, SystemClock, VaultFolder, settings::Settings};

/// A device that waits to be let in.
pub struct Waiting {
    wish: Wish,
    place: Place,
    joining: Joining,
    bucket: Arc<dyn Bucket>,
    /// Until it is in: what syncs the folder next takes it.
    lock: Mutex<Option<File>>,
}

/// Uses an invitation. `place` is where this computer finds the bucket, if not where the other one does: a network disk
/// has another path here.
pub fn join(wish: Wish, text: &str, place: Option<Place>) -> Result<Waiting, SyncError> {
    let lock = Mutex::new(Some(new_here(&wish)?));
    VaultFolder::open(&wish.root)?;
    let invitation = Invitation::parse(text, &SystemClock)?;
    let place = place.unwrap_or_else(|| invitation.place.clone());
    apart(&wish.root, &place)?;
    let bucket = bucket(&place, &invitation.access_key, &invitation.secret_key, wish.classical, &Stop::default())?;
    let joining = block_on(Joining::ask(invitation, &wish.name, &*bucket, &SystemChance))?;
    Ok(Waiting { wish, place, joining, bucket, lock })
}

impl Waiting {
    /// The number to compare with the other screen, once the other device saw this one; `None` until then. To ask again
    /// every second or two.
    pub fn number(&self) -> Result<Option<String>, SyncError> {
        block_on(self.joining.number(&*self.bucket, &SystemClock))
    }

    /// The vault, once the other device said yes; `None` until then. To ask again every second or two.
    pub fn granted(&self) -> Result<Option<Settings>, SyncError> {
        let Some(secrets) = block_on(self.joining.granted(&*self.bucket, &SystemClock))? else { return Ok(None) };
        let keys = keys(&self.wish.root, secrets.vault, self.wish.keys);
        let kept = keys.keep(&secrets).map_err(SyncError::Keys);
        let settings = kept.and_then(|()| settle(&self.wish, self.place.clone(), &secrets));
        // Nothing would lead to them. The answer is still in the bucket, for another try.
        let settings = settings.inspect_err(|_| keys.forget_later())?;
        drop(self.lock.lock().unwrap_or_else(PoisonError::into_inner).take());
        // Only tidying: the vault is joined even if the network goes now.
        block_on(self.joining.clear(&*self.bucket)).ok();
        Ok(Some(settings))
    }
}
