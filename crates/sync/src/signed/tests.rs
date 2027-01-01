//! The form itself. Whose entries and snapshots count is tested in `log` and `snapshot`.

use super::*;
use crate::{
    crypto::identity::Seeds,
    model::Hash,
    testing::{NoChance, SeededChance},
};

const SECRET: [u8; 32] = [7; 32];
const VAULT: VaultId = VaultId(Hash([9; 32]));
const SPOT: Spot<'_> = Spot { kind: &ENTRY, vault: &VAULT, seq: 5 };

fn device(n: u64) -> Identity {
    Identity::of(&Seeds::new(&SeededChance::new(n)).unwrap())
}

fn object(text: &str) -> Vec<u8> {
    SPOT.write(&text, (3, &SECRET), &device(1), &SeededChance::new(9)).unwrap()
}

#[test]
fn what_was_written_opens_and_names_its_writer() {
    let bytes = object("hello");
    assert_eq!(bytes[..HEADER], *b"STKS\x01\x03\0\0\0");
    assert_eq!(epoch(&bytes), Ok(Some(3)));
    let opened = SPOT.open(&bytes, &SECRET).unwrap();
    assert_eq!(opened.json, b"\"hello\"");
    assert!(opened.is_by(&device(1).member("", 1)));
    assert!(!opened.is_by(&device(2).member("", 1)));
}

#[test]
fn it_opens_in_its_own_spot_and_with_its_own_key_only() {
    let bytes = object("hello");
    assert!(Spot { seq: 6, ..SPOT }.open(&bytes, &SECRET).is_none());
    assert!(Spot { vault: &VaultId(Hash([8; 32])), ..SPOT }.open(&bytes, &SECRET).is_none());
    assert!(Spot { kind: &SNAPSHOT, ..SPOT }.open(&bytes, &SECRET).is_none());
    assert!(SPOT.open(&bytes, &[8; 32]).is_none());
}

/// Someone with the key seals again, elsewhere, what another device signed.
#[test]
fn a_signature_is_good_for_one_spot_only() {
    let (writer, packed) = (device(1), deflate(b"{}").unwrap());
    let signature = writer.sign.sign(&SPOT.message(&packed));
    let is_by = |spot: Spot<'_>, packed: &[u8]| {
        let sealed = spot.seal(&body(packed, &signature), (3, &SECRET), &SeededChance::new(9)).unwrap();
        spot.open(&sealed, &SECRET).unwrap().is_by(&writer.member("", 1))
    };
    assert!(is_by(SPOT, &packed));
    assert!(!is_by(Spot { seq: 6, ..SPOT }, &packed));
    assert!(!is_by(Spot { vault: &VaultId(Hash([8; 32])), ..SPOT }, &packed));
    assert!(!is_by(Spot { kind: &SNAPSHOT, ..SPOT }, &packed));
    assert!(!is_by(SPOT, &deflate(b"[]").unwrap()));
}

#[test]
fn an_object_cut_short_or_changed_by_one_bit_does_not_open() {
    let bytes = object("hello");
    for length in 0..bytes.len() {
        assert!(epoch(&bytes[..length]).is_ok());
        assert!(SPOT.open(&bytes[..length], &SECRET).is_none(), "{length}");
    }
    for at in (0..HEADER + 40).chain((HEADER..bytes.len()).step_by(97)).chain([bytes.len() - 1]) {
        let mut changed = bytes.clone();
        changed[at] ^= 1;
        assert!(SPOT.open(&changed, &SECRET).is_none(), "{at}");
    }
}

/// Only who has the key can make these.
#[test]
fn a_body_cut_short_before_it_was_sealed_names_no_writer() {
    let (writer, packed) = (device(1), deflate(b"{\"a\":1}").unwrap());
    let whole = body(&packed, &writer.sign.sign(&SPOT.message(&packed)));
    let member = writer.member("", 1);
    let is_good = |body: &[u8]| {
        let sealed = SPOT.seal(body, (3, &SECRET), &SeededChance::new(9)).unwrap();
        SPOT.open(&sealed, &SECRET).is_some_and(|opened| opened.is_by(&member))
    };
    assert!(is_good(&whole));
    // Every length up to the signature, and some within it: each costs a check.
    for length in (0..packed.len() + 8).chain((0..whole.len()).step_by(41)).chain([whole.len() - 1]) {
        assert!(!is_good(&whole[..length]), "{length}");
    }
    assert!(!is_good(&[&whole[..], b"\0"].concat()));
    // A length far beyond what follows it.
    assert!(!is_good(&[&u32::MAX.to_le_bytes()[..], &whole[4..]].concat()));
}

#[test]
fn a_newer_version_is_an_error_and_anything_else_is_not_ours() {
    let mut bytes = object("hello");
    for version in [2, 255] {
        bytes[MAGIC.len()] = version;
        assert_eq!(epoch(&bytes), Err(SyncError::TooNew));
        assert_eq!(epoch(&bytes[..=MAGIC.len()]), Err(SyncError::TooNew));
    }
    bytes[MAGIC.len()] = 0;
    assert_eq!(epoch(&bytes), Ok(None));
    for other in [&b""[..], b"STK", b"STKS", b"STKS\x01\0\0\0", b"<html>\xff\xff\xff\xff\xff"] {
        assert_eq!(epoch(other), Ok(None), "{other:?}");
    }
}

#[test]
fn inflating_stops_at_the_bound() {
    let packed = deflate(&[0; 1000]).unwrap();
    assert!(packed.len() < 50);
    assert_eq!(inflate(&packed, 1000), Some(vec![0; 1000]));
    assert_eq!(inflate(&packed, 999), None);
    assert_eq!(inflate(b"\xff\xff\xff", 1000), None);
}

#[test]
fn what_could_not_be_read_back_is_not_written() {
    let small = Kind { label: b"", purpose: Purpose::Log, most: 6 };
    let spot = Spot { kind: &small, ..SPOT };
    let write = |text: &str| spot.write(&text, (3, &SECRET), &device(1), &SeededChance::new(9));
    assert!(write("four").is_ok());
    assert_eq!(write("fives"), Err(BucketError::TooLarge.into()));
    assert!(matches!(SPOT.write(&"", (3, &SECRET), &device(1), &NoChance), Err(SyncError::Keys(_))));
}
