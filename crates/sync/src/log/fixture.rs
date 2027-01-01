//! A small vault in memory, for the tests of the log and of the snapshots: what its log says so far, and the means to
//! write in it what an honest device never would.

use serde_json::{Value, json};

use super::*;
use crate::{
    crypto::{identity::Seeds, seal::sha256},
    testing::SeededChance,
};

pub fn seeds(n: u64) -> Seeds {
    Seeds::new(&SeededChance::new(n)).unwrap()
}

pub fn device(n: u64) -> Identity {
    Identity::of(&seeds(n))
}

pub fn vault_path(text: &str) -> VaultPath {
    VaultPath::new(text).unwrap()
}

pub fn change(path: &str) -> FileChange {
    let version = Version { hash: Hash([3; 32]), size: 0, mtime: 5, pieces: Vec::new() };
    FileChange { path: vault_path(path), was: None, now: Some(version), more: Map::new() }
}

/// What a device knows after the last entry. Every object written so far is kept, as in the bucket.
pub struct Vault {
    pub id: VaultId,
    pub desk: Identity,
    pub lap: Identity,
    pub keys: Vec<(Epoch, [u8; 32])>,
    pub roster: Roster,
    pub log: Vec<Vec<u8>>,
}

pub const SALT: Hash = Hash([1; 32]);

impl Vault {
    /// The first entry alone.
    pub fn new() -> Vault {
        let desk = device(1);
        let me = desk.member("desk", 1);
        let id = vault_id(&me.sign, &me.kem, &SALT);
        let keys = vec![(1, [11; 32])];
        let mut vault = Vault { id, desk, lap: device(2), keys, roster: Roster::default(), log: Vec::new() };
        let first = vault.genesis();
        vault.add(&first, 1);
        vault
    }

    /// With both devices in.
    pub fn of_two() -> Vault {
        let mut vault = Vault::new();
        let entry = Entry { admit: Some(vault.lap.member("lap", 2)), ..vault.next(&vault.desk) };
        vault.add(&entry, 1);
        vault
    }

    pub fn genesis(&self) -> Entry {
        let admit = Some(self.desk.member("desk", 1));
        Entry { seq: 1, prev: Hash::default(), epoch: 1, salt: Some(SALT), admit, ..self.next(&self.desk) }
    }

    pub fn seq(&self) -> u64 {
        self.log.len() as u64
    }

    pub fn chain(&self) -> Hash {
        self.log.last().map(|bytes| sha256(bytes)).unwrap_or_default()
    }

    /// An entry that changes nothing yet.
    pub fn next(&self, by: &Identity) -> Entry {
        let (seq, prev, epoch) = (self.seq() + 1, self.chain(), self.roster.epoch);
        let (files, more) = (Vec::new(), Map::new());
        Entry { seq, prev, epoch, device: by.id, at: 7, salt: None, files, admit: None, revoke: None, more }
    }

    /// Takes `lap` off, as `desk` would write it.
    pub fn revocation(&self) -> Entry {
        let keys = vec![Wrapped { to: self.desk.id, key: "sealed".into() }];
        let revoke = Some(Revoke { device: self.lap.id, epoch: self.roster.epoch + 1, keys });
        Entry { revoke, ..self.next(&self.desk) }
    }

    pub fn secrets(&self, seeds: Seeds, trusted: &[&Identity]) -> Secrets {
        Secrets {
            vault: self.id,
            identity: seeds,
            keys: self.keys.clone(),
            trusted: trusted.iter().map(|id| id.id).collect(),
            access_key: String::new(),
            secret_key: String::new(),
        }
    }

    pub fn secret(&self, epoch: Epoch) -> &[u8; 32] {
        &self.keys.iter().find(|(n, _)| *n == epoch).unwrap().1
    }

    /// An object signed by `by` for the next number, whatever it says.
    pub fn forge(&self, says: &Value, epoch: Epoch, secret: &[u8; 32], by: &Identity) -> Vec<u8> {
        let spot = Spot { kind: &ENTRY, vault: &self.id, seq: self.seq() + 1 };
        spot.write(says, (epoch, secret), by, &SeededChance::new(self.seq() + 100)).unwrap()
    }

    /// The same, sealed as it should be.
    pub fn object(&self, says: &Value, by: &Identity) -> Vec<u8> {
        let epoch = self.roster.epoch.max(1);
        self.forge(says, epoch, self.secret(epoch), by)
    }

    pub fn read(&self, bytes: &[u8]) -> Result<Read, SyncError> {
        read(bytes, self.seq() + 1, self.chain(), &self.id, &self.keys, &self.roster)
    }

    /// Why the next entry, saying this, is void.
    pub fn void(&self, entry: &Entry, by: &Identity) -> &'static str {
        match self.read(&self.object(&json!(entry), by)).unwrap() {
            Read::Void(why) => why,
            Read::Counts(entry) => panic!("it counts: {entry:?}"),
        }
    }

    pub fn counts(&self, entry: &Entry, by: &Identity) -> bool {
        self.read(&self.object(&json!(entry), by)) == Ok(Read::Counts(Box::new(entry.clone())))
    }

    /// Reads an object as every device would, and goes on from there.
    pub fn take(&mut self, bytes: Vec<u8>) {
        if let Read::Counts(entry) = self.read(&bytes).unwrap() {
            self.roster = apply(&self.roster, &entry);
            if let Some(revoke) = &entry.revoke {
                self.keys.push((revoke.epoch, [10 + revoke.epoch as u8; 32]));
            }
        }
        self.log.push(bytes);
    }

    /// An entry of device 1 or 2, through the front door.
    pub fn add(&mut self, entry: &Entry, by: u64) {
        let (secrets, id) = (self.secrets(seeds(by), &[]), device(by));
        let bytes = write(entry, &secrets, &id, &SeededChance::new(entry.seq)).unwrap();
        assert_eq!(self.read(&bytes), Ok(Read::Counts(Box::new(entry.clone()))));
        self.take(bytes);
    }
}
