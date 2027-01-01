//! Every reason an entry is void, and what must not make it so. What an attacker can do is in `threats`.

use serde_json::json;

use super::{
    fixture::{Vault, change, device, seeds, vault_path},
    *,
};
use crate::testing::SeededChance;

#[test]
fn an_entry_is_read_as_it_was_written() {
    let mut vault = Vault::of_two();
    let mut entry = Entry { files: vec![change("a.md"), change("Été/b c.pdf")], ..vault.next(&vault.lap) };
    entry.files[1].was = Some(Hash([4; 32]));
    entry.files.push(FileChange { now: None, ..change("gone.md") });
    vault.add(&entry, 2);
    let names: Vec<_> = vault.roster.members.iter().map(|m| (m.name.as_str(), m.since, m.until)).collect();
    assert_eq!((names.as_slice(), vault.roster.epoch), (&[("desk", 1, None), ("lap", 2, None)][..], 1));
    assert_eq!(key(&vault.id, 42), format!("stacks/{}/log/0000000042", vault.id));
}

#[test]
fn what_a_newer_version_added_is_kept() {
    let vault = Vault::new();
    let mut says = json!(Entry { files: vec![change("a.md")], ..vault.next(&vault.desk) });
    says["texts"] = json!([{ "of": "a.pdf", "pages": 3 }]);
    says["files"][0]["tint"] = json!({ "deep": [1, null, "x"] });
    let Ok(Read::Counts(entry)) = vault.read(&vault.object(&says, &vault.desk)) else { panic!() };
    assert_eq!(json!(entry), says);
}

#[test]
fn an_entry_of_another_number_log_or_key_is_void() {
    let vault = Vault::of_two();
    let good = vault.next(&vault.desk);
    assert!(vault.counts(&good, &vault.desk));
    let void = |entry: Entry| vault.void(&entry, &vault.desk);
    assert_eq!(void(Entry { seq: 4, ..good.clone() }), "it says it is another entry");
    assert_eq!(void(Entry { seq: 1, ..good.clone() }), "it says it is another entry");
    assert_eq!(void(Entry { epoch: 2, ..good.clone() }), "it says it is another entry");
    let other = vault.object(&json!(Entry { prev: Hash::default(), ..good.clone() }), &vault.desk);
    assert_eq!(vault.read(&other), Err(SyncError::WentBack));
    // The header says another key: one that is not there yet, or was never.
    for epoch in [0, 2, u32::MAX] {
        let bytes = vault.forge(&json!(good), epoch, vault.secret(1), &vault.desk);
        let newer = epoch > 1;
        let expected = if newer { Err(SyncError::WentBack) } else { Ok(Read::Void("not under the key in force")) };
        assert_eq!(vault.read(&bytes), expected);
    }
    // It names the right key, and another sealed it.
    let bytes = vault.forge(&json!(good), 1, &[99; 32], &vault.desk);
    assert_eq!(vault.read(&bytes), Ok(Read::Void("it does not open")));
}

#[test]
fn only_a_device_of_the_vault_writes_in_its_own_name() {
    let vault = Vault::of_two();
    let stranger = device(3);
    assert_eq!(vault.void(&vault.next(&stranger), &stranger), "its device is not in the vault");
    // Each in the other's name.
    assert_eq!(vault.void(&vault.next(&vault.desk), &vault.lap), "its signature is wrong");
    assert_eq!(vault.void(&vault.next(&vault.lap), &vault.desk), "its signature is wrong");
    assert_eq!(vault.void(&vault.next(&vault.desk), &stranger), "its signature is wrong");
}

/// Each half of the signature, and each half of the key, by someone who broke the other one.
#[test]
fn both_halves_of_a_signature_must_be_right() {
    let vault = Vault::of_two();
    let (own, other) = (seeds(1), seeds(3));
    let halves = |ed, ml| Identity { sign: crate::crypto::sign::SecretKey::from_seeds(ed, ml), ..device(1) };
    let good = vault.next(&vault.desk);
    assert!(vault.counts(&good, &halves(own.ed, own.ml)));
    assert_eq!(vault.void(&good, &halves(other.ed, own.ml)), "its signature is wrong");
    assert_eq!(vault.void(&good, &halves(own.ed, other.ml)), "its signature is wrong");
}

#[test]
fn a_path_has_one_spelling_and_stays_in_the_vault() {
    let vault = Vault::new();
    let read = |path: &str| {
        let mut says = json!(Entry { files: vec![change("good.md")], ..vault.next(&vault.desk) });
        says["files"][0]["path"] = json!(path);
        vault.read(&vault.object(&says, &vault.desk)).unwrap()
    };
    for good in ["a.md", "a/b/c.md", ".git/config", "Caf\u{e9}.md", "a b/…"] {
        assert!(matches!(read(good), Read::Counts(_)), "{good}");
    }
    for bad in [
        "../x",
        "a/../b",
        "..",
        "/x",
        "//x",
        "C:/x",
        "\\x",
        "a\\b",
        "a//b",
        "a/",
        "./a",
        "a/./b",
        ".",
        "",
        "a\0b",
        "a\nb",
        "Cafe\u{301}.md",
    ] {
        assert_eq!(read(bad), Read::Void("it cannot be read"), "{bad:?}");
    }
}

#[test]
fn an_entry_names_a_file_once_and_not_too_many() {
    let vault = Vault::new();
    let of = |files| Entry { files, ..vault.next(&vault.desk) };
    let twice = of(vec![change("a.md"), change("b.md"), change("a.md")]);
    assert_eq!(vault.void(&twice, &vault.desk), "it names a file twice, or the vault itself");
    // Two files where the disk tells letters apart.
    assert!(vault.counts(&of(vec![change("a.md"), change("A.md")]), &vault.desk));
    let many = |n: usize| of((0..n).map(|i| change(&format!("{i}"))).collect());
    assert!(vault.counts(&many(MOST_FILES), &vault.desk));
    assert_eq!(vault.void(&many(MOST_FILES + 1), &vault.desk), "it has too many files");
}

#[test]
fn what_is_not_an_entry_is_void() {
    let vault = Vault::new();
    let mut without = json!(vault.next(&vault.desk));
    without.as_object_mut().unwrap().remove("device");
    for says in [json!(null), json!([]), json!("entry"), json!({}), without] {
        assert_eq!(vault.read(&vault.object(&says, &vault.desk)), Ok(Read::Void("it cannot be read")), "{says}");
    }
    for bytes in [&b""[..], b"STKS", b"STKS\x01", b"STKS\x00\x01\0\0\0", b"<html></html>"] {
        assert_eq!(vault.read(bytes), Ok(Read::Void("not an entry")));
    }
    assert_eq!(vault.read(b"STKS\x01\x01\0\0\0"), Ok(Read::Void("it does not open")));
    assert_eq!(vault.read(b"STKS\x02"), Err(SyncError::TooNew));
}

#[test]
fn an_object_cut_short_anywhere_is_void() {
    let vault = Vault::of_two();
    let bytes = vault.object(&json!(vault.next(&vault.lap)), &vault.lap);
    assert!(matches!(vault.read(&bytes), Ok(Read::Counts(_))));
    for length in 0..bytes.len() {
        assert!(matches!(vault.read(&bytes[..length]), Ok(Read::Void(_))), "{length}");
    }
}

/// Clocks differ, and some are years off.
#[test]
fn an_entry_counts_whatever_its_clock_said() {
    let vault = Vault::new();
    for at in [i64::MIN, -1, 0, 4_102_444_800_000, i64::MAX] {
        assert!(vault.counts(&Entry { at, ..vault.next(&vault.desk) }, &vault.desk), "{at}");
    }
}

/// The others may count the entry: to pass over it would be to part from them.
#[test]
fn a_key_this_device_lacks_is_an_error() {
    let mut vault = Vault::of_two();
    vault.add(&vault.revocation(), 1);
    let bytes = vault.object(&json!(vault.next(&vault.desk)), &vault.desk);
    assert!(matches!(vault.read(&bytes), Ok(Read::Counts(_))));
    vault.keys.pop();
    assert_eq!(vault.read(&bytes), Err(SyncError::Keys("2".into())));
    // Under the old key, it is void for all: no need of the new one to know.
    let old = vault.forge(&json!(vault.next(&vault.desk)), 1, vault.secret(1), &vault.desk);
    assert_eq!(vault.read(&old), Ok(Read::Void("not under the key in force")));
}

#[test]
fn a_device_is_let_in_with_its_own_name_and_whole_keys() {
    let vault = Vault::of_two();
    let guest = device(3).member("tab", 3);
    let admit = |member: Member| Entry { admit: Some(member), ..vault.next(&vault.lap) };
    assert!(vault.counts(&admit(guest.clone()), &vault.lap));
    let wrong = "the device it lets in is not one";
    for member in [
        Member { id: vault.desk.id, ..guest.clone() },
        Member { since: 2, ..guest.clone() },
        Member { until: Some(9), ..guest.clone() },
        Member { sign: device(4).member("", 3).sign, ..guest.clone() },
    ] {
        assert_eq!(vault.void(&admit(member), &vault.lap), wrong);
    }
    // Names that fit keys no one can use.
    for (sign, kem) in [("".to_owned(), guest.kem.clone()), (guest.sign.clone(), "AAAA".to_owned())] {
        let id = crate::crypto::identity::device_id(&sign, &kem);
        assert_eq!(vault.void(&admit(Member { id, sign, kem, ..guest.clone() }), &vault.lap), wrong);
    }
    assert_eq!(vault.void(&admit(vault.desk.member("x", 3)), &vault.lap), "the device it lets in is in already");
}

#[test]
fn a_device_is_taken_off_with_a_new_key_for_each_that_stays() {
    let mut vault = Vault::of_two();
    let good = vault.revocation();
    let with = |change: &dyn Fn(&mut Revoke)| {
        let mut entry = good.clone();
        change(entry.revoke.as_mut().unwrap());
        vault.void(&entry, &vault.desk)
    };
    for epoch in [0, 1, 3] {
        assert_eq!(with(&|r| r.epoch = epoch), "its new key is not the next");
    }
    assert_eq!(with(&|r| r.device = device(3).id), "the device it takes off is not in the vault");
    let keys = "its new key is not for every device that stays";
    assert_eq!(with(&|r| r.keys.clear()), keys);
    assert_eq!(with(&|r| r.keys[0].to = r.device), keys);
    assert_eq!(with(&|r| r.keys.push(r.keys[0].clone())), keys);
    assert_eq!(with(&|r| r.keys.push(Wrapped { to: r.device, key: String::new() })), keys);
    let itself = Entry { device: vault.lap.id, ..good.clone() };
    assert_eq!(vault.void(&itself, &vault.lap), "its device takes itself off");
    let both = Entry { admit: Some(device(3).member("tab", 3)), ..good.clone() };
    assert_eq!(vault.void(&both, &vault.desk), "it lets a device in and takes one off");

    vault.add(&good, 1);
    assert_eq!((vault.roster.epoch, vault.roster.member(&vault.lap.id).unwrap().until), (2, Some(3)));
    let again = Entry { revoke: Some(Revoke { epoch: 3, ..good.revoke.unwrap() }), ..vault.next(&vault.desk) };
    assert_eq!(vault.void(&again, &vault.desk), "the device it takes off is not in the vault");
    // Let in again, it is one member, and may write.
    vault.add(&Entry { admit: Some(vault.lap.member("lap", 4)), ..vault.next(&vault.desk) }, 1);
    assert_eq!(vault.roster.members.len(), 2);
    assert!(vault.counts(&vault.next(&vault.lap), &vault.lap));
}

#[test]
fn an_entry_no_one_would_count_is_not_written() {
    let vault = Vault::of_two();
    let refused = |entry: Entry| {
        let secrets = vault.secrets(seeds(1), &[]);
        write(&entry, &secrets, &vault.desk, &SeededChance::new(1)).unwrap_err()
    };
    let good = vault.next(&vault.desk);
    let root = FileChange { path: vault_path(""), ..change("a.md") };
    for entry in [
        Entry { files: vec![change("a.md"), change("a.md")], ..good.clone() },
        Entry { files: vec![root], ..good.clone() },
        Entry { admit: Some(device(3).member("tab", 9)), ..good.clone() },
        Entry { epoch: 2, ..vault.genesis() },
        vault.next(&vault.lap),
    ] {
        assert!(matches!(refused(entry), SyncError::Damaged(_)));
    }
    assert_eq!(refused(Entry { epoch: 2, ..good }), SyncError::Keys("2".into()));
}
