use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, atomic::AtomicBool},
    time::Duration,
};

use futures::executor::block_on;
use logic::lang::tr;
use platform::{lock, secrets, transfer::Policy};
use sync::{
    Changes, Saved, Secrets, SyncError, VaultId,
    bucket::{
        retry::Patient,
        s3::{Place, S3},
    },
    doors::{Bucket, KeyStore, State},
    engine::{Doors, Engine, begin},
};

use crate::{
    FolderBucket, Keys, SavedState, SystemChance, SystemClock, VaultFolder, Web,
    keys::Beside,
    settings::{KeysIn, Settings},
};

mod joining;
mod places;

pub use joining::{Waiting, join};
use places::{apart, disks, forget_state, state_place};

pub const FOLDER: &str = "file:";
const PATIENCE: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub struct Wish {
    pub root: PathBuf,
    pub name: String,
    pub rules: Vec<String>,
    pub classical: bool,
    pub keys: KeysIn,
}

pub struct Opened {
    pub engine: Engine,
    pub folder: VaultFolder,
    pub lock: File,
}

fn keys(root: &Path, vault: VaultId, keys: KeysIn) -> Keys {
    Keys::new(store(keys), format!("sync-{vault}-{:016x}", platform::config::folder_id(root)))
}

fn store(keys: KeysIn) -> secrets::Store {
    match keys {
        KeysIn::Keychain => secrets::Store::keychain(PATIENCE),
        KeysIn::File => secrets::Store::folder(),
    }
}

type Stop = Arc<AtomicBool>;

fn bucket(
    place: &Place,
    access: &str,
    secret: &str,
    classical: bool,
    stop: &Stop,
) -> Result<Arc<dyn Bucket>, SyncError> {
    let clock = Arc::new(SystemClock);
    if let Some(folder) = place.endpoint.strip_prefix(FOLDER) {
        return Ok(Arc::new(Patient::new(FolderBucket::open(Path::new(folder))?, clock).stopped_by(stop.clone())));
    }
    Ok(Arc::new(Patient::new(s3(place, access, secret, classical)?, clock).stopped_by(stop.clone())))
}

fn s3(place: &Place, access: &str, secret: &str, classical: bool) -> Result<S3, SyncError> {
    let policy = if classical { Policy::AllowClassical } else { Policy::PostQuantum };
    let web = Arc::new(Web::new(policy)?);
    Ok(S3::new(place.clone(), access, secret, web, Arc::new(SystemClock))?)
}

fn doors(
    root: &Path,
    bucket: Arc<dyn Bucket>,
    keys: impl KeyStore + 'static,
) -> Result<(Doors, VaultFolder), SyncError> {
    let folder = VaultFolder::open(root)?;
    let doors = Doors {
        folder: Arc::new(folder.clone()),
        bucket,
        keys: Arc::new(keys),
        clock: Arc::new(SystemClock),
        chance: Arc::new(SystemChance),
    };
    Ok((doors, folder))
}

pub fn create(wish: &Wish, place: Place, access: &str, secret: &str) -> Result<Settings, SyncError> {
    let _lock = new_here(wish)?;
    apart(&wish.root, &place)?;
    if !place.endpoint.starts_with(FOLDER) {
        block_on(s3(&place, access, secret, wish.classical)?.check())?;
    }
    let bucket = bucket(&place, access, secret, wish.classical, &Stop::default())?;
    let kept = Arc::new(Mutex::new(None));
    let (doors, _) = doors(&wish.root, bucket, Named(wish.root.clone(), wish.keys, kept.clone()))?;
    let made = block_on(begin(&doors, &wish.name, access, secret)).and_then(|secrets| settle(wish, place, &secrets));
    if made.is_err()
        && let Some(keys) = kept.lock().unwrap_or_else(PoisonError::into_inner).take()
    {
        keys.forget_later();
    }
    made
}

struct Named(PathBuf, KeysIn, Arc<Mutex<Option<Keys>>>);

impl KeyStore for Named {
    fn keep(&self, secrets: &Secrets) -> Result<(), String> {
        let keys = keys(&self.0, secrets.vault, self.1);
        *self.2.lock().unwrap_or_else(PoisonError::into_inner) = Some(keys.clone());
        keys.keep(secrets)
    }
}

fn new_here(wish: &Wish) -> Result<File, SyncError> {
    if platform::config::holds_home(&wish.root) {
        return Err(SyncError::Refused(platform::config::home_refusal().into()));
    }
    let lock = lock(&state_place(&wish.root)?)?;
    match Settings::load(&wish.root)? {
        Some(_) => {
            Err(SyncError::Refused(tr("this folder is synced already", "ce dossier est déjà synchronisé").into()))
        }
        None => {
            let name = format!("sync-trial-{:016x}", platform::config::folder_id(&wish.root));
            Keys::new(store(wish.keys), name).rehearse().map_err(SyncError::Keys)?;
            Ok(lock)
        }
    }
}

fn settle(wish: &Wish, place: Place, secrets: &Secrets) -> Result<Settings, SyncError> {
    forget_state(&wish.root)?;
    let root = platform::real::real(&wish.root);
    let Wish { name, rules, classical, keys, .. } = wish.clone();
    let settings = Settings { root, vault: secrets.vault, place, name, rules, classical, keys, on: true };
    settings.save()?;
    Ok(settings)
}

fn kept(settings: &Settings) -> Result<(Keys, Secrets), SyncError> {
    let keys = keys(&settings.root, settings.vault, settings.keys);
    let secrets = keys.load().map_err(SyncError::Keys)?;
    let gone = || SyncError::Keys(tr("they are not on this computer", "elles ne sont pas sur cet ordinateur").into());
    let secrets = secrets.ok_or_else(gone)?;
    Ok((keys, secrets))
}

fn lock(state: &Path) -> Result<std::fs::File, SyncError> {
    let lock = lock::take(&state.with_file_name("sync.lock")).map_err(|e| SyncError::State(e.to_string()))?;
    lock.ok_or(SyncError::InUse)
}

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
    keys.keep(&secrets).map_err(SyncError::Keys)?;
    let now = Settings::load(&new.root)?.ok_or(SyncError::Stopped)?;
    let new = Settings { place: new.place, classical, ..now };
    new.save()?;
    Ok(new)
}

pub fn open(settings: &Settings) -> Result<Opened, SyncError> {
    let state = state_place(&settings.root)?;
    let lock = lock(&state)?;
    let (keys, secrets) = kept(settings)?;
    let stop = Stop::default();
    let bucket = bucket(&settings.place, &secrets.access_key, &secrets.secret_key, settings.classical, &stop)?;
    let (mut doors, folder) = doors(&settings.root, bucket, keys)?;
    let folder = folder.remembering(&disks(&state))?;
    doors.folder = Arc::new(folder.clone());
    let state = SavedState::open(&state).map_err(SyncError::State)?;
    let mut engine = Engine::open(doors, Box::new(state), secrets, settings.rules()?)?;
    engine.stop_with(stop);
    Ok(Opened { engine, folder, lock })
}

pub fn remembered(settings: &Settings) -> Result<Option<Saved>, SyncError> {
    SavedState::peek(&state_place(&settings.root)?).map_err(SyncError::State)
}

pub fn engine_without_memory(settings: &Settings) -> Result<Engine, SyncError> {
    let (keys, secrets) = kept(settings)?;
    let bucket =
        bucket(&settings.place, &secrets.access_key, &secrets.secret_key, settings.classical, &Stop::default())?;
    let (doors, _) = doors(&settings.root, bucket, Beside(keys))?;
    Engine::open(doors, Box::new(Forgetful), secrets, settings.rules()?)
}

struct Forgetful;

impl State for Forgetful {
    fn load(&mut self) -> Result<Saved, String> {
        Ok(Saved::default())
    }

    fn save(&mut self, _: &Changes) -> Result<(), String> {
        Ok(())
    }
}

pub fn is_last(settings: &Settings) -> Result<bool, SyncError> {
    let mut engine = engine_without_memory(settings)?;
    match block_on(engine.catch_up()) {
        Err(SyncError::Revoked) => Ok(false),
        read => {
            read?;
            let (me, members) = (engine.me(), &engine.saved().roster.members);
            Ok(!members.iter().any(|member| member.until.is_none() && member.id != me))
        }
    }
}

pub fn leave(settings: &Settings) -> Result<(), SyncError> {
    let _lock = if settings.root.is_dir() { Some(lock(&state_place(&settings.root)?)?) } else { None };
    keys(&settings.root, settings.vault, settings.keys).forget().map_err(SyncError::Keys)?;
    if settings.root.is_dir() {
        forget_state(&settings.root)?;
    }
    settings.forget();
    Ok(())
}
