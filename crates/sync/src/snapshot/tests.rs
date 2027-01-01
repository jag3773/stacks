//! Whose word is taken, and for what.

use serde_json::{Value, json};

use super::*;
use crate::{
    log::{
        Entry, FileChange,
        fixture::{Vault, device, seeds, vault_path},
    },
    model::{Member, Version},
    testing::SeededChance,
};

fn remote(seq: u64) -> Remote {
    let version = Version { hash: Hash([3; 32]), size: 0, mtime: 5, pieces: Vec::new() };
    Remote { version: Some(version), was: None, seq, device: device(1).id, at: 7 }
}

fn snapshot(vault: &Vault, by: &Identity) -> Snapshot {
    let deleted = Remote { version: None, was: Some(Hash([3; 32])), ..remote(1) };
    let files = vec![(vault_path("a.md"), remote(2)), (vault_path("Été/b.md"), deleted)];
    Snapshot { seq: vault.seq(), chain: vault.chain(), roster: vault.roster.clone(), device: by.id, files }
}

/// What a device that trusts `trusted` makes of a snapshot that says this.
fn read_json(vault: &Vault, says: &Value, by: &Identity, trusted: &[&Identity]) -> Option<Snapshot> {
    let epoch = vault.roster.epoch;
    let spot = Spot { kind: &SNAPSHOT, vault: &vault.id, seq: vault.seq() };
    let bytes = spot.write(says, (epoch, vault.secret(epoch)), by, &SeededChance::new(50)).unwrap();
    read(&bytes, LAST - vault.seq(), &vault.secrets(seeds(3), trusted)).unwrap()
}

fn says(snapshot: &Snapshot) -> Value {
    let files: Vec<_> =
        snapshot.files.iter().map(|(p, remote)| json!({ "path": p.as_str(), "remote": remote })).collect();
    let Snapshot { seq, chain, roster, device, .. } = snapshot;
    json!({ "seq": seq, "chain": chain, "roster": roster, "device": device, "files": files })
}

fn write_by(vault: &Vault, snapshot: &Snapshot, by: u64) -> Vec<u8> {
    write(snapshot, &vault.secrets(seeds(by), &[]), &device(by), &SeededChance::new(60)).unwrap()
}

#[test]
fn a_snapshot_by_a_trusted_device_is_read_as_it_was_written() {
    let vault = Vault::of_two();
    let whole = snapshot(&vault, &vault.desk);
    let bytes = write_by(&vault, &whole, 1);
    let read_by = |trusted: &[&Identity]| read(&bytes, LAST - 2, &vault.secrets(seeds(3), trusted));
    assert_eq!(read_by(&[&vault.desk]), Ok(Some(whole.clone())));
    assert_eq!(read_by(&[&vault.lap]), Ok(None), "its author is not trusted");
    assert_eq!(read_by(&[]), Ok(None));
    // A field added later does not stop this version.
    let mut more = says(&whole);
    more["texts"] = json!([1]);
    assert_eq!(read_json(&vault, &more, &vault.desk, &[&vault.desk]), Some(whole));
}

#[test]
fn the_newest_is_listed_first() {
    let vault = Vault::new().id;
    assert_eq!(key(&vault, 42), format!("stacks/{vault}/snap/9999999957"));
    assert!(key(&vault, 1_000) < key(&vault, 999) && key(&vault, 42).starts_with(&prefix(&vault)));
    assert_eq!(key(&vault, u64::MAX), format!("{}0000000000", prefix(&vault)));
}

#[test]
fn a_snapshot_is_good_for_its_own_number_and_vault_only() {
    let vault = Vault::of_two();
    let bytes = write_by(&vault, &snapshot(&vault, &vault.desk), 1);
    let secrets = vault.secrets(seeds(3), &[&vault.desk]);
    for number in [LAST - 1, LAST - 3, LAST, LAST + 1, 0, u64::MAX] {
        assert_eq!(read(&bytes, number, &secrets), Ok(None), "{number}");
    }
    let mut other = secrets.clone();
    other.vault = VaultId(Hash([5; 32]));
    assert_eq!(read(&bytes, LAST - 2, &other), Ok(None));
    for length in 0..bytes.len() {
        assert_eq!(read(&bytes[..length], LAST - 2, &secrets), Ok(None), "{length}");
    }
    assert_eq!(read(b"STKS\x02", LAST - 2, &secrets), Err(SyncError::TooNew));
    // Signed for another number, and sealed again here.
    let mut moved = says(&snapshot(&vault, &vault.desk));
    moved["seq"] = json!(3);
    assert_eq!(read_json(&vault, &moved, &vault.desk, &[&vault.desk]), None);
}

/// Anyone with the key can write a roster where a trusted name has keys of their own.
#[test]
fn a_trusted_name_with_another_devices_keys_is_not_believed() {
    let vault = Vault::of_two();
    let trusted = &[&vault.desk];
    let whole = snapshot(&vault, &vault.desk);
    assert!(read_json(&vault, &says(&whole), &vault.desk, trusted).is_some());
    assert_eq!(read_json(&vault, &says(&whole), &vault.lap, trusted), None, "signed by another");
    let mut stolen = whole.clone();
    let keys = vault.lap.member("", 1);
    stolen.roster.members[0] =
        Member { id: vault.desk.id, sign: keys.sign, kem: keys.kem, ..whole.roster.members[0].clone() };
    assert_eq!(read_json(&vault, &says(&stolen), &vault.lap, trusted), None);
}

#[test]
fn an_author_outside_its_own_roster_is_not_believed() {
    let vault = Vault::of_two();
    let trusted = &[&vault.desk];
    let mut off = snapshot(&vault, &vault.desk);
    off.roster.members[0].until = Some(2);
    assert_eq!(read_json(&vault, &says(&off), &vault.desk, trusted), None);
    off.roster.members.remove(0);
    assert_eq!(read_json(&vault, &says(&off), &vault.desk, trusted), None);
}

/// `lap` was taken off, and this device trusted it once. It writes, under the key it has, a past where it is still in.
#[test]
fn a_device_taken_off_is_not_believed_by_who_knows_a_newer_key() {
    let mut vault = Vault::of_two();
    let old = snapshot(&vault, &vault.lap);
    let bytes = write_by(&vault, &old, 2);
    let trusting = |vault: &Vault| vault.secrets(seeds(3), &[&vault.desk, &vault.lap]);
    assert_eq!(read(&bytes, LAST - 2, &trusting(&vault)), Ok(Some(old)));
    vault.add(&vault.revocation(), 1);
    assert_eq!(read(&bytes, LAST - 2, &trusting(&vault)), Ok(None));
    // The new key under the number of the old one, and the other way round.
    let mut lies = snapshot(&vault, &vault.desk);
    assert!(read_json(&vault, &says(&lies), &vault.desk, &[&vault.desk]).is_some());
    lies.roster.epoch = 1;
    assert_eq!(read_json(&vault, &says(&lies), &vault.desk, &[&vault.desk]), None);
    lies.roster.epoch = 3;
    assert_eq!(read_json(&vault, &says(&lies), &vault.desk, &[&vault.desk]), None);
    // A device that has not learned the new key yet reads the log, which gives it.
    let newer = write_by(&vault, &snapshot(&vault, &vault.desk), 1);
    vault.keys.pop();
    assert_eq!(read(&newer, LAST - 3, &trusting(&vault)), Ok(None));
}

#[test]
fn a_snapshot_that_contradicts_itself_is_not_believed() {
    let vault = Vault::of_two();
    let whole = snapshot(&vault, &vault.desk);
    let read = |says: &Value| read_json(&vault, says, &vault.desk, &[&vault.desk]);
    let with = |change: &dyn Fn(&mut Snapshot)| {
        let mut wrong = whole.clone();
        change(&mut wrong);
        read(&says(&wrong))
    };
    assert!(with(&|_| ()).is_some());
    assert_eq!(with(&|s| s.files.push(s.files[0].clone())), None);
    assert_eq!(with(&|s| s.files[0].1.seq = 3), None);
    assert_eq!(with(&|s| s.roster.members.push(s.roster.members[1].clone())), None);
    assert_eq!(with(&|s| s.roster.members[1].since = 3), None);
    assert!(with(&|s| s.roster.members[1].until = Some(2)).is_some());
    assert_eq!(with(&|s| s.roster.members[1].until = Some(3)), None);
    assert_eq!(with(&|s| s.roster.members[1].id = device(4).id), None);
    for path in ["../x", "a//b", "/x", "Cafe\u{301}.md", ""] {
        let mut wrong = says(&whole);
        wrong["files"][0]["path"] = json!(path);
        assert_eq!(read(&wrong), None, "{path:?}");
    }
    for wrong in [json!(null), json!({}), json!([])] {
        assert_eq!(read(&wrong), None);
    }
}

#[test]
fn a_snapshot_goes_on_where_the_log_does() {
    let mut vault = Vault::of_two();
    let bytes = write_by(&vault, &snapshot(&vault, &vault.desk), 1);
    let start = read(&bytes, LAST - 2, &vault.secrets(seeds(3), &[&vault.desk])).unwrap().unwrap();
    let change = FileChange { path: vault_path("c.md"), was: None, now: None, more: Default::default() };
    vault.add(&Entry { files: vec![change], ..vault.next(&vault.lap) }, 2);
    let next = crate::log::read(&vault.log[2], start.seq + 1, start.chain, &vault.id, &vault.keys, &start.roster);
    assert!(matches!(next, Ok(crate::log::Read::Counts(_))));
}
