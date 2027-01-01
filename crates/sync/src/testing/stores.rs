//! A device's memory and its keys, kept in memory: they can fail, and be lost.

use std::{
    collections::BTreeMap,
    fmt::Debug,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde::{Serialize, de::DeserializeOwned};

use super::power::{CUT, Power};
use crate::{
    doors::{KeyStore, State},
    model::{Changes, Saved, Secrets},
};

/// What a device remembers. Clones are the same memory: one goes to the engine, one stays with the test.
#[derive(Clone, Debug, Default)]
pub struct MemoryState {
    inside: Arc<Mutex<Remembered>>,
    power: Power,
}

#[derive(Debug, Default)]
struct Remembered {
    saved: Saved,
    saves: Vec<Changes>,
    /// By the number of the save, from 1.
    faults: BTreeMap<usize, bool>,
    asked: usize,
    unreadable: bool,
}

impl MemoryState {
    pub fn new() -> MemoryState {
        MemoryState::default()
    }

    /// A device that remembers this already.
    pub fn of(saved: Saved) -> MemoryState {
        let state = MemoryState::new();
        state.inside().saved = saved;
        state
    }

    pub fn with_power(self, power: &Power) -> MemoryState {
        MemoryState { power: power.clone(), ..self }
    }

    /// Makes a save fail, counted from 1 since the beginning: the next is `asked() + 1`. Nothing is written if not
    /// `written`; all of it is otherwise, and the engine does not know.
    pub fn fail(&self, save: usize, written: bool) {
        self.inside().faults.insert(save, written);
    }

    /// `load` fails from now on, or works again.
    pub fn unreadable(&self, unreadable: bool) {
        self.inside().unreadable = unreadable;
    }

    /// The state file was deleted: nothing of it is left.
    pub fn forget_everything(&self) {
        self.inside().saved = Saved::default();
    }

    /// What is remembered now.
    pub fn saved(&self) -> Saved {
        self.inside().saved.clone()
    }

    /// Every save that was written, in order.
    pub fn saves(&self) -> Vec<Changes> {
        self.inside().saves.clone()
    }

    /// How many saves were asked for, failed ones too.
    pub fn asked(&self) -> usize {
        self.inside().asked
    }

    fn inside(&self) -> MutexGuard<'_, Remembered> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State for MemoryState {
    fn load(&mut self) -> Result<Saved, String> {
        let inside = self.inside();
        match (self.power.is_on(), inside.unreadable) {
            (false, _) => Err(CUT.to_string()),
            (_, true) => Err("the state cannot be read".to_string()),
            _ => Ok(inside.saved.clone()),
        }
    }

    fn save(&mut self, changes: &Changes) -> Result<(), String> {
        let mut inside = self.inside();
        inside.asked += 1;
        let asked = inside.asked;
        let fault = inside.faults.remove(&asked);
        if fault == Some(false) && self.power.is_on() {
            return Err("the state cannot be written".to_string());
        }
        if !self.power.spend() {
            return Err(CUT.to_string());
        }
        // On a copy that takes the place of the old one at once: no half of it is ever seen.
        let mut saved = inside.saved.clone();
        apply(&mut saved, changes);
        inside.saved = saved;
        inside.saves.push(changes.clone());
        if fault.is_some() { Err("the state was written, and did not say so".to_string()) } else { Ok(()) }
    }
}

/// `saved` after `changes`. The last row of a path wins, and an empty one is forgotten. Every value is written as JSON
/// and read back, as a real store does: what does not survive it fails the test here.
fn apply(saved: &mut Saved, changes: &Changes) {
    if let Some(head) = &changes.head {
        saved.head = stored(head);
    }
    if let Some(roster) = &changes.roster {
        saved.roster = stored(roster);
    }
    for (path, row) in &changes.rows {
        if row.is_empty() {
            saved.rows.remove(path);
        } else {
            saved.rows.insert(path.clone(), stored(row));
        }
    }
    if let Some(claims) = &changes.claims {
        saved.claims = stored(claims);
    }
    if changes.clear_sent {
        saved.sent.clear();
    }
    for piece in &changes.sent {
        // One place for one content, the newest.
        saved.sent.retain(|known| known.id != piece.id);
        saved.sent.push(stored(piece));
    }
}

fn stored<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) -> T {
    let json = serde_json::to_string(value).expect("a value of the state is written as JSON");
    let back = serde_json::from_str(&json).expect("a value of the state is read back from JSON");
    assert_eq!(&back, value, "a value of the state does not survive being stored");
    back
}

/// A keychain. Clones are the same one.
#[derive(Clone, Debug, Default)]
pub struct MemoryKeys {
    inside: Arc<Mutex<Kept>>,
    power: Power,
}

#[derive(Debug, Default)]
struct Kept {
    secrets: Option<Secrets>,
    times: usize,
    failing: bool,
}

impl MemoryKeys {
    pub fn new() -> MemoryKeys {
        MemoryKeys::default()
    }

    pub fn with_power(self, power: &Power) -> MemoryKeys {
        MemoryKeys { power: power.clone(), ..self }
    }

    /// What was last kept.
    pub fn kept(&self) -> Option<Secrets> {
        self.inside().secrets.clone()
    }

    /// How many times something was kept.
    pub fn times(&self) -> usize {
        self.inside().times
    }

    /// `keep` fails from now on, and keeps what it has; or works again.
    pub fn failing(&self, failing: bool) {
        self.inside().failing = failing;
    }

    fn inside(&self) -> MutexGuard<'_, Kept> {
        self.inside.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl KeyStore for MemoryKeys {
    fn keep(&self, secrets: &Secrets) -> Result<(), String> {
        let mut inside = self.inside();
        if inside.failing && self.power.is_on() {
            return Err("the keychain is locked".to_string());
        }
        if !self.power.spend() {
            return Err(CUT.to_string());
        }
        inside.secrets = Some(secrets.clone());
        inside.times += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use logic::path::VaultPath;

    use super::*;
    use crate::model::{Claim, Hash, Head, ObjectName, Piece, Row, VaultId};

    fn path(s: &str) -> VaultPath {
        VaultPath::new(s).unwrap()
    }

    fn piece(id: u8, object: u8) -> Piece {
        Piece { id: Hash([id; 32]), object: ObjectName([object; 16]), at: 0, len: 1, epoch: 1 }
    }

    fn changes(seq: u64, rows: &[(&str, bool)]) -> Changes {
        let head = Some(Head { seq, chain: Hash([1; 32]) });
        let rows = rows.iter().map(|(p, left_out)| (path(p), Row { left_out: *left_out, ..Row::default() }));
        Changes { head, rows: rows.collect(), ..Changes::default() }
    }

    #[test]
    fn a_save_adds_to_what_is_known_and_an_empty_row_is_forgotten() {
        let mut state = MemoryState::new();
        let first = Changes {
            claims: Some(vec![Claim { seq: 1, object: Hash::default() }]),
            sent: vec![piece(1, 1), piece(2, 1)],
            ..changes(1, &[("a", true), ("b", true)])
        };
        state.save(&first).unwrap();
        state.save(&Changes { sent: vec![piece(1, 2)], ..changes(2, &[("a", false)]) }).unwrap();
        let saved = state.load().unwrap();
        assert_eq!((saved.head.seq, saved.claims.len()), (2, 1), "what a save does not name stays");
        assert_eq!(saved.rows.keys().map(VaultPath::as_str).collect::<Vec<_>>(), ["b"]);
        assert_eq!(saved.sent, [piece(2, 1), piece(1, 2)]);
        state.save(&Changes { clear_sent: true, sent: vec![piece(3, 3)], ..Changes::default() }).unwrap();
        assert_eq!(state.saved().sent, [piece(3, 3)]);
        assert_eq!(state.saves().len(), 3);
    }

    #[test]
    fn a_failed_save_writes_nothing_or_everything() {
        let mut state = MemoryState::new();
        state.fail(1, false);
        state.fail(2, true);
        assert!(state.save(&changes(1, &[("a", true)])).is_err());
        assert_eq!(state.saved(), Saved::default());
        assert!(state.save(&changes(1, &[("a", true)])).is_err());
        assert_eq!((state.saved().head.seq, state.saved().rows.len()), (1, 1));
        assert!(state.save(&changes(2, &[])).is_ok());
        assert_eq!((state.asked(), state.saves().len()), (3, 2));
        state.unreadable(true);
        assert!(state.load().is_err());
        state.unreadable(false);
        state.forget_everything();
        assert_eq!(state.load().unwrap(), Saved::default());
    }

    #[test]
    fn one_cut_stops_the_memory_and_the_keys_together() {
        let power = Power::new();
        let (mut state, keys) = (MemoryState::new().with_power(&power), MemoryKeys::new().with_power(&power));
        power.cut_after(1);
        state.save(&changes(1, &[])).unwrap();
        assert!(state.save(&changes(2, &[])).is_err() && state.load().is_err());
        assert!(keys.keep(&secrets(1)).is_err() && keys.kept().is_none());
        power.restore();
        assert_eq!(state.load().unwrap().head.seq, 1);
        keys.keep(&secrets(1)).unwrap();
        keys.failing(true);
        assert!(keys.keep(&secrets(2)).is_err());
        assert!(keys.kept() == Some(secrets(1)) && keys.times() == 1);
    }

    fn secrets(n: u8) -> Secrets {
        Secrets {
            vault: VaultId(Hash([n; 32])),
            identity: crate::crypto::identity::Seeds { ed: [n; 32], ml: [n; 32], kem: [n; 32] },
            keys: vec![(1, [n; 32])],
            trusted: Vec::new(),
            access_key: String::new(),
            secret_key: String::new(),
        }
    }
}
