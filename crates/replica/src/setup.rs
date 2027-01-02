use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError, atomic::AtomicBool},
    time::Duration,
};

use futures::executor::block_on;
use logic::{lang::tr, path::VaultPath};
use platform::{lock, secrets, transfer::Policy};
use sync::{
    Changes, Row, Saved, Secrets, SyncError, VaultId,
    bucket::{
        retry::Patient,
        s3::{Place, S3},
    },
    doors::{Bucket, Folder, KeyStore, State},
    engine::{Doors, Engine, begin},
};

use crate::{
    FolderBucket, Keys, SavedState, SystemChance, SystemClock, VaultFolder, Web,
    keys::Beside,
    settings::{KeysIn, Settings},
};

mod joining;
mod moving;
mod places;

pub use joining::{Waiting, join};
pub use moving::reconnect;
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
    let made =
        block_on(begin(&doors, &wish.name, access, secret)).and_then(|secrets| settle(wish, place, &secrets, false));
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

fn settle(wish: &Wish, place: Place, secrets: &Secrets, newcomer: bool) -> Result<Settings, SyncError> {
    let state = state_place(&wish.root)?;
    forget_state(&state)?;
    if newcomer {
        let begun = SavedState::open(&state)
            .and_then(|mut state| state.save(&Changes { newcomer: Some(true), ..Changes::default() }));
        begun.map_err(SyncError::State)?;
    }
    let root = platform::real::real(&wish.root);
    let Wish { name, rules, classical, keys, .. } = wish.clone();
    let unapplied = Vec::new();
    let settings = Settings { root, vault: secrets.vault, place, name, rules, unapplied, classical, keys, on: true };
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

pub fn unsent(settings: &Settings, saved: &Saved) -> Result<BTreeSet<VaultPath>, SyncError> {
    let seen = VaultFolder::open(&settings.root)?.scan(&settings.rules()?)?;
    let known = |path: &VaultPath| saved.rows.get(path).filter(|row| !row.left_out);
    let looks: BTreeMap<_, _> = seen.files.into_iter().collect();
    let new = looks
        .iter()
        .filter(|(path, look)| known(path).and_then(|row| row.local).is_none_or(|local| local.look != **look));
    let waits = |path: &VaultPath, row: &Row| {
        !row.left_out && row.local.map(|l| l.hash) != row.there().map(|v| v.hash)
            || known(path).is_some_and(|row| row.local.is_some() && !looks.contains_key(path))
    };
    let waiting = saved.rows.iter().filter(|(path, row)| waits(path, row)).map(|(path, _)| path);
    Ok(new.map(|(path, _)| path).chain(waiting).cloned().collect())
}

pub fn engine_without_memory(settings: &Settings) -> Result<Engine, SyncError> {
    let (keys, secrets) = kept(settings)?;
    let bucket =
        bucket(&settings.place, &secrets.access_key, &secrets.secret_key, settings.classical, &Stop::default())?;
    without_memory(settings, bucket, &keys, secrets)
}

fn without_memory(
    settings: &Settings,
    bucket: Arc<dyn Bucket>,
    keys: &Keys,
    secrets: Secrets,
) -> Result<Engine, SyncError> {
    let (doors, _) = doors(&settings.root, bucket, Beside(keys.clone()))?;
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
    let state = SavedState::of(&settings.root);
    let _lock = lock(&state)?;
    keys(&settings.root, settings.vault, settings.keys).forget().map_err(SyncError::Keys)?;
    forget_state(&state)?;
    settings.forget();
    Ok(())
}
