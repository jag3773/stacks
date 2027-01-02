use futures::executor::block_on;
use logic::lang::tr;
use sync::{SyncError, bucket::s3::Place, doors::KeyStore};

use super::{
    FOLDER, Stop, bucket, kept, lock,
    places::{apart, state_place},
    remembered, s3, without_memory,
};
use crate::settings::Settings;

pub fn reconnect(
    settings: &Settings,
    place: Option<Place>,
    access: Option<(String, String)>,
    classical: bool,
) -> Result<Settings, SyncError> {
    let _lock = lock(&state_place(&settings.root)?)?;
    let (keys, mut secrets) = kept(settings)?;
    if let Some((access, secret)) = access {
        (secrets.access_key, secrets.secret_key) = (access, secret);
    }
    let new = Settings { place: place.unwrap_or_else(|| settings.place.clone()), classical, ..settings.clone() };
    apart(&new.root, &new.place)?;
    if !new.place.endpoint.starts_with(FOLDER) {
        block_on(s3(&new.place, &secrets.access_key, &secrets.secret_key, classical)?.check())?;
    }
    let bucket = bucket(&new.place, &secrets.access_key, &secrets.secret_key, classical, &Stop::default())?;
    if block_on(bucket.read(&sync::log::key(&new.vault, 1), Some((0, 1)), 1))?.is_none() {
        return Err(SyncError::Refused(
            tr("this vault is not in that bucket", "ce coffre n'est pas dans ce bucket").into(),
        ));
    }
    let head = remembered(settings)?.unwrap_or_default().head;
    let holds = match head.seq {
        0 => {
            let mut engine = without_memory(&new, bucket, &keys, secrets.clone())?;
            let read = block_on(engine.catch_up());
            secrets = engine.secrets().clone();
            read
        }
        _ if block_on(sync::log::holds(&*bucket, &new.vault, head))? => Ok(()),
        _ => Err(SyncError::WentBack),
    };
    match holds {
        Err(SyncError::WentBack) => {
            return Err(SyncError::Refused(
                tr(
                    "that bucket lacks the last changes this device has seen: the copy is older, or not whole. Nothing is changed here",
                    "il manque à ce bucket les derniers changements que cet appareil a vus : la copie est plus ancienne, ou incomplète. Rien n'est changé ici",
                )
                .into(),
            ));
        }
        holds => holds?,
    }
    keys.keep(&secrets).map_err(SyncError::Keys)?;
    let place = new.place;
    let moved = Settings::change(&settings.root, |now| (now.place, now.classical) = (place, classical))?;
    moved.ok_or(SyncError::Stopped)
}
