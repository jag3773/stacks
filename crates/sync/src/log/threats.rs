//! What someone can do who should not write in the log: the bucket's owner, who has no key, and a device taken off,
//! which kept its old keys and its way into the bucket. They can stop the sync; they cannot make a device believe
//! anything. Also the first entry, on which all the trust in the log rests.

use serde_json::json;

use super::{
    fixture::{SALT, Vault, change, device},
    *,
};
use crate::testing::SeededChance;

/// A vault of two with one file, and the entry that took `lap` off as its last.
fn after_revocation() -> Vault {
    let mut vault = Vault::of_two();
    vault.add(&Entry { files: vec![change("a.md")], ..vault.next(&vault.desk) }, 1);
    vault.add(&vault.revocation(), 1);
    vault
}

fn is_void(vault: &Vault, bytes: &[u8]) -> bool {
    matches!(vault.read(bytes), Ok(Read::Void(_)))
}

/// Void, or under a key that was never announced, which stops the sync.
fn changes_nothing(vault: &Vault, bytes: &[u8], stops: bool) -> bool {
    if stops { vault.read(bytes) == Err(SyncError::WentBack) } else { is_void(vault, bytes) }
}

#[test]
fn a_device_taken_off_changes_nothing_with_its_old_keys() {
    let mut vault = after_revocation();
    let deletes = vec![FileChange { now: None, ..change("a.md") }];
    let entry = Entry { files: deletes, ..vault.next(&vault.lap) };
    let (old, before) = (*vault.secret(1), vault.roster.clone());
    // Under the key it has, whatever number it gives it, in its own name or in another's.
    for epoch in [1, 2, 3] {
        for (says, by) in
            [(json!(entry), &vault.lap), (json!(Entry { device: vault.desk.id, ..entry.clone() }), &vault.lap)]
        {
            assert!(changes_nothing(&vault, &vault.forge(&says, epoch, &old, by), epoch > 2), "{epoch}");
            let mut says = says;
            says["epoch"] = json!(1);
            assert!(changes_nothing(&vault, &vault.forge(&says, epoch, &old, by), epoch > 2), "{epoch}");
        }
    }
    // Even with the new key, had it been given it: its time is over.
    assert_eq!(vault.void(&entry, &vault.lap), "its device is not in the vault");
    // It lets itself in again, or a friend, or takes the other off.
    let mut friend = json!(Entry { epoch: 1, admit: Some(device(3).member("friend", 5)), ..vault.next(&vault.lap) });
    assert!(is_void(&vault, &vault.forge(&friend, 1, &old, &vault.lap)));
    friend["admit"] = json!(vault.lap.member("lap", 5));
    assert!(is_void(&vault, &vault.forge(&friend, 1, &old, &vault.lap)));
    // What it took a number with is passed over, and the others go on from there.
    vault.take(vault.forge(&json!(entry), 1, &old, &vault.lap));
    assert_eq!(vault.roster, before);
    vault.add(&Entry { files: vec![change("b.md")], ..vault.next(&vault.desk) }, 1);
}

/// It puts another entry in place of the one that took it off. A device that read the true one is not moved: the log
/// goes on from that, and what follows the false one is void. One that read the false one stops at the next true entry.
#[test]
fn a_device_taken_off_cannot_write_the_past_again_for_who_read_it() {
    let vault = after_revocation();
    let mut false_log = Vault::of_two();
    false_log.take(vault.log[2].clone());
    false_log.add(&Entry { files: vec![change("evil.md")], ..false_log.next(&false_log.lap) }, 2);
    assert_ne!(false_log.chain(), vault.chain());
    let next = false_log.object(&json!(false_log.next(&false_log.lap)), &false_log.lap);
    assert!(is_void(&vault, &next));
    // Nor can the true log go on from the false one, so the two never mix.
    let next = vault.object(&json!(vault.next(&vault.desk)), &vault.desk);
    assert_eq!(false_log.read(&next), Err(SyncError::WentBack));
}

#[test]
fn the_owner_of_the_bucket_cannot_move_an_object() {
    let vault = after_revocation();
    for (at, bytes) in vault.log.iter().enumerate() {
        assert!(is_void(&vault, bytes), "entry {} again", at + 1);
    }
    // At its own number, after another past.
    let second = &vault.log[1];
    let read_second = |vault_id: &VaultId, prev| {
        let first = Vault::new();
        read(second, 2, prev, vault_id, &first.keys, &first.roster)
    };
    assert!(matches!(read_second(&vault.id, Vault::new().chain()), Ok(Read::Counts(_))));
    assert_eq!(read_second(&vault.id, Hash([5; 32])), Err(SyncError::WentBack));
    // In another vault, had the same key been given to both.
    assert_eq!(read_second(&VaultId(Hash([5; 32])), Vault::new().chain()), Ok(Read::Void("it does not open")));
}

/// Anything without the key, at any number: it is void, or it stops the sync.
#[test]
fn the_owner_of_the_bucket_cannot_make_an_entry() {
    let mut vault = after_revocation();
    let before = vault.roster.clone();
    let stranger = device(3);
    let made = vault.forge(&json!(vault.next(&vault.desk)), 2, &[0; 32], &stranger);
    assert!(is_void(&vault, &made));
    let mut flipped = vault.object(&json!(vault.next(&vault.desk)), &vault.desk);
    *flipped.last_mut().unwrap() ^= 1;
    assert!(is_void(&vault, &flipped));
    assert_eq!(vault.read(b"STKS\xff"), Err(SyncError::TooNew));
    vault.take(made);
    assert_eq!(vault.roster, before);
    // An entry left out: the one that follows it names another past.
    let (cut, last) = (Vault::of_two(), vault.log[3].clone());
    assert!(is_void(&cut, &last));
}

/// A member writes it: no one else has the key.
#[test]
fn a_few_bytes_do_not_fill_the_memory() {
    let vault = Vault::new();
    let bomb = {
        use std::io::Write;
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        for _ in 0..65 {
            encoder.write_all(&[b' '; 1 << 20]).unwrap();
        }
        encoder.finish().unwrap()
    };
    assert!(bomb.len() < 1 << 17);
    let spot = Spot { kind: &ENTRY, vault: &vault.id, seq: 2 };
    let bytes = spot.write_packed(&bomb, (1, vault.secret(1)), &vault.desk, &SeededChance::new(1)).unwrap();
    assert_eq!(vault.read(&bytes), Ok(Read::Void("it does not open")));
}

fn first(entry: &Entry, by: &Identity, vault: &VaultId) -> Result<Read, SyncError> {
    let spot = Spot { kind: &ENTRY, vault, seq: 1 };
    let bytes = spot.write(entry, (1, &[11; 32]), by, &SeededChance::new(1)).unwrap();
    read(&bytes, 1, Hash::default(), vault, &[(1, [11; 32])], &Roster::default())
}

/// Not void: with no first entry there is no vault to go on with.
#[test]
fn a_first_entry_that_is_not_this_vaults_is_an_error() {
    let vault = Vault::new();
    let (good, evil) = (vault.genesis(), device(3));
    let refused = |entry: &Entry, by: &Identity| {
        let damaged = SyncError::Damaged(format!("{}: it is not the first entry of this vault", key(&vault.id, 1)));
        first(entry, by, &vault.id) == Err(damaged)
    };
    assert!(matches!(first(&good, &vault.desk, &vault.id), Ok(Read::Counts(_))));
    // Someone else's vault, whole in itself, under this one's name.
    let theirs = Entry { device: evil.id, admit: Some(evil.member("evil", 1)), ..good.clone() };
    assert!(refused(&theirs, &evil));
    // Its maker's keys, with another salt or none.
    assert!(refused(&Entry { salt: Some(Hash([2; 32])), ..good.clone() }, &vault.desk));
    assert!(refused(&Entry { salt: None, ..good.clone() }, &vault.desk));
    // It lets somebody else in: who signs is who comes in, and the vault's name is made of the maker.
    assert!(refused(&Entry { admit: theirs.admit.clone(), ..good.clone() }, &evil));
    assert!(refused(&Entry { device: evil.id, ..good.clone() }, &vault.desk));
    for (entry, by) in [
        (Entry { admit: None, ..good.clone() }, &vault.desk),
        (Entry { device: evil.id, ..good.clone() }, &evil),
        (Entry { epoch: 2, ..good.clone() }, &vault.desk),
        (Entry { prev: Hash([1; 32]), ..good.clone() }, &vault.desk),
    ] {
        assert!(matches!(first(&entry, by, &vault.id), Err(SyncError::Damaged(_))), "{entry:?}");
    }
    let garbage = read(b"?", 1, Hash::default(), &vault.id, &vault.keys, &Roster::default());
    assert!(matches!(garbage, Err(SyncError::Damaged(_))));
    let no_key = read(&vault.log[0], 1, Hash::default(), &vault.id, &[], &Roster::default());
    assert_eq!(no_key, Err(SyncError::Keys("1".into())));
}

#[test]
fn a_vaults_name_depends_on_each_key_and_on_the_salt() {
    let (me, other) = (device(1).member("", 1), device(2).member("", 1));
    let names = [
        vault_id(&me.sign, &me.kem, &SALT),
        vault_id(&other.sign, &me.kem, &SALT),
        vault_id(&me.sign, &other.kem, &SALT),
        vault_id(&me.sign, &me.kem, &Hash([2; 32])),
    ];
    assert_eq!(names.iter().collect::<std::collections::BTreeSet<_>>().len(), 4);
    // Worked out apart from this program. Were it to change, every vault would be another.
    let fixed = "9acdcec56d325a8753eb251d3043057f9628e9a5f1fdda22a984a59977305289";
    assert_eq!(vault_id("SIGN", "KEM", &SALT).to_string(), fixed);
}
