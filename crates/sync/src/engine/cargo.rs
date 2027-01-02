use std::{collections::HashMap, sync::Arc};

use futures::{StreamExt, future::BoxFuture, stream::FuturesUnordered};
use logic::lang::tr;

use super::{Engine, contents::object_key};
use crate::{
    crypto::seal::{Key, Purpose, sha256},
    doors::{Bucket, Chance, Created},
    error::SyncError,
    model::{Epoch, Hash, ObjectName, Piece, VaultId},
};

pub(super) const PIECE: usize = 8 << 20;

type Landing = BoxFuture<'static, Result<Vec<Piece>, SyncError>>;

pub(super) struct Cargo {
    bucket: Arc<dyn Bucket>,
    chance: Arc<dyn Chance>,
    vault: VaultId,
    epoch: Epoch,
    key: Key,
    pub known: HashMap<Hash, Piece>,
    pack: Option<(ObjectName, Vec<u8>, Vec<Piece>)>,
    pub flying: FuturesUnordered<Landing>,
}

impl Cargo {
    pub fn new(engine: &Engine) -> Result<Cargo, SyncError> {
        let (vault, epoch) = (engine.secrets.vault, engine.saved.roster.epoch);
        let secret = engine.secrets.key(epoch).ok_or_else(|| SyncError::Keys(epoch.to_string()))?;
        let known = engine.saved.sent.iter().filter(|p| p.epoch == epoch).map(|p| (p.id, p.clone())).collect();
        Ok(Cargo {
            bucket: engine.doors.bucket.clone(),
            chance: engine.doors.chance.clone(),
            vault,
            epoch,
            key: Key::derive(secret, &vault, Purpose::Piece),
            known,
            pack: None,
            flying: FuturesUnordered::new(),
        })
    }

    pub fn load(&mut self, clear: &[u8], small: bool) -> Result<Piece, SyncError> {
        let chance = |e: std::io::Error| SyncError::Keys(e.to_string());
        let id = sha256(clear);
        if let Some(piece) = self.known.get(&id) {
            return Ok(piece.clone());
        }
        let sealed = self.key.seal(&*self.chance, &id.0, clear).map_err(chance)?;
        let mut pack = match self.pack.take() {
            Some(pack) if small => pack,
            waiting => {
                let mut name = ObjectName::default();
                self.chance.fill(&mut name.0).map_err(chance)?;
                self.pack = waiting;
                (name, Vec::new(), Vec::new())
            }
        };
        let (at, len) = (pack.1.len() as u64, sealed.len() as u32);
        let piece = Piece { id, object: pack.0, at, len, epoch: self.epoch };
        pack.1.extend(sealed);
        pack.2.push(piece.clone());
        self.known.insert(id, piece.clone());
        match small && pack.1.len() < PIECE {
            true => self.pack = Some(pack),
            false => self.launch(pack),
        }
        Ok(piece)
    }

    fn launch(&self, (object, bytes, pieces): (ObjectName, Vec<u8>, Vec<Piece>)) {
        let (bucket, key) = (self.bucket.clone(), object_key(&self.vault, &object));
        self.flying.push(Box::pin(async move {
            match bucket.create(&key, bytes).await? {
                Created::New => Ok(pieces),
                Created::Taken => {
                    let text = tr("an object has this name already", "un objet porte déjà ce nom");
                    Err(SyncError::Damaged(text.to_owned()))
                }
            }
        }));
    }

    pub fn close(&mut self) {
        if let Some(pack) = self.pack.take() {
            self.launch(pack);
        }
    }

    pub async fn landed(&mut self) -> Result<Option<Vec<Piece>>, SyncError> {
        self.flying.next().await.transpose()
    }
}
