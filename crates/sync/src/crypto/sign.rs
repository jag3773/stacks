//! Signing: what a device wrote, no one else can have written.
//!
//! Ed25519 and ML-DSA-65 both sign, and both must hold: a forger has to break the two. The bytes signed are the same
//! for both, and whoever calls says in them what they are for.

use std::fmt;

use base64::{Engine, prelude::BASE64_STANDARD};
use ed25519_dalek as ed;
use ed25519_dalek::Signer;
use ml_dsa::{EncodedVerifyingKey, MlDsa65};
use zeroize::Zeroize;

const ED_PUBLIC: usize = ed::PUBLIC_KEY_LENGTH;
const ED_SIGNATURE: usize = ed::SIGNATURE_LENGTH;
const ML_SIGNATURE: usize = 3309;

/// The length of every signature.
pub const SIGNATURE: usize = ED_SIGNATURE + ML_SIGNATURE;

/// What others check a device's signatures with. Written in base64, Ed25519 first.
///
/// Reading one from base64 costs more than checking a signature with it: keep it when there are many.
#[derive(Clone, Debug, PartialEq)]
pub struct PublicKey {
    ed: ed::VerifyingKey,
    /// Large, and mostly on the heap already.
    ml: Box<ml_dsa::VerifyingKey<MlDsa65>>,
}

impl PublicKey {
    pub fn to_base64(&self) -> String {
        BASE64_STANDARD.encode([&self.ed.as_bytes()[..], &self.ml.encode()].concat())
    }

    /// `None` if it is not one, or if its Ed25519 half is one of the few that signatures by anyone would satisfy.
    pub fn from_base64(text: &str) -> Option<PublicKey> {
        let bytes = BASE64_STANDARD.decode(text).ok()?;
        let (ed, ml) = bytes.split_at_checked(ED_PUBLIC)?;
        let ed = ed::VerifyingKey::from_bytes(ed.try_into().ok()?).ok().filter(|key| !key.is_weak())?;
        let ml = Box::new(ml_dsa::VerifyingKey::decode(&EncodedVerifyingKey::<MlDsa65>::try_from(ml).ok()?));
        Some(PublicKey { ed, ml })
    }

    /// Both halves must hold. Anything that is not exactly a signature is refused.
    pub fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        let Some((ed, ml)) = signature.split_at_checked(ED_SIGNATURE) else { return false };
        self.verify_ed(message, ed) && self.verify_ml(message, ml)
    }

    /// Strict: of the signatures the loose check lets through, some are good for several messages or keys.
    fn verify_ed(&self, message: &[u8], signature: &[u8]) -> bool {
        ed::Signature::from_slice(signature).is_ok_and(|s| self.ed.verify_strict(message, &s).is_ok())
    }

    fn verify_ml(&self, message: &[u8], signature: &[u8]) -> bool {
        // An empty context, as in FIPS 204 when none is given: the message itself says what it is for.
        ml_dsa::Signature::<MlDsa65>::try_from(signature).is_ok_and(|s| self.ml.verify_with_context(message, b"", &s))
    }
}

/// Signs for this device. Both keys wipe themselves when dropped.
pub struct SecretKey {
    ed: ed::SigningKey,
    /// Large, and mostly on the heap already.
    ml: Box<ml_dsa::SigningKey<MlDsa65>>,
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

impl SecretKey {
    pub fn from_seeds(mut ed: [u8; 32], mut ml: [u8; 32]) -> SecretKey {
        let key = SecretKey {
            ed: ed::SigningKey::from_bytes(&ed),
            ml: Box::new(ml_dsa::SigningKey::from_seed((&ml).into())),
        };
        ed.zeroize();
        ml.zeroize();
        key
    }

    pub fn public(&self) -> PublicKey {
        PublicKey { ed: self.ed.verifying_key(), ml: Box::new(ml_dsa::Keypair::verifying_key(&*self.ml)) }
    }

    /// The same message always gets the same signature, in both halves. ML-DSA can also mix fresh chance in, which
    /// guards a device whose attacker makes its processor err or measures its power; this takes no chance, so that
    /// signing never fails. FIPS 204 allows both, and the signatures are checked alike.
    pub fn sign(&self, message: &[u8]) -> Vec<u8> {
        // Two things can fail: a context above 255 bytes, and 13,000 tries in a row that each succeed one time in five.
        let ml = self.ml.expanded_key().sign_deterministic(message, b"").expect("no context, and tries enough");
        let mut signature = Vec::with_capacity(SIGNATURE);
        signature.extend_from_slice(&self.ed.sign(message).to_bytes());
        signature.extend_from_slice(&ml.encode());
        signature
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::seal::sha256;

    fn device(n: u8) -> SecretKey {
        SecretKey::from_seeds([n; 32], [n + 100; 32])
    }

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    fn hex32(text: &str) -> [u8; 32] {
        hex(text).try_into().unwrap()
    }

    /// Tests 2 and 3 of RFC 8032, section 7.1.
    #[test]
    fn the_ed25519_half_gives_the_published_examples() {
        for (seed, public, message, signature) in [
            (
                "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
                "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
                "72",
                "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
                 085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
            ),
            (
                "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
                "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
                "af82",
                "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
                 18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
            ),
        ] {
            let key = SecretKey::from_seeds(hex32(seed), [0; 32]);
            assert_eq!(key.public().ed.to_bytes(), hex32(public));
            assert_eq!(key.sign(&hex(message))[..ED_SIGNATURE], hex(signature));
        }
    }

    /// Tests 1, 6 and 17 of Wycheproof's `mldsa_65_sign_seed_test.json`: one try, and twelve. Long values are here as
    /// their SHA-256.
    #[test]
    fn the_ml_dsa_half_gives_the_published_examples() {
        let key = SecretKey::from_seeds([0; 32], [0x2a; 32]);
        let public = "b7acce2ddb11f8cc1aa46e2bafac6eacfa2b732ef192bd636ad8d3a56d649c66";
        assert_eq!(sha256(&key.public().ml.encode()).to_string(), public);
        let numbered = |n: u8| [&[n][..], &[0; 31]].concat();
        for (message, signature) in [
            (b"Hello world".to_vec(), "39fbbb0d97a52c79844213b325af823a7f16a174e00a5b3daeb3e6e6d1c89681"),
            (numbered(0x07), "54dffec43b1410c8f11bd3f9534830dd2cb98fcd3809a2af3634a89d936954d9"),
            (numbered(0x10), "c422cd93494f1c308995759704d7fc128397d74b4aba452431183f607d24ebe2"),
        ] {
            assert_eq!(sha256(&key.sign(&message)[ED_SIGNATURE..]).to_string(), signature);
        }
    }

    #[test]
    fn a_signature_holds_for_its_message_and_its_device_only() {
        let signature = device(1).sign(b"a note");
        assert_eq!(signature.len(), SIGNATURE);
        assert!(device(1).public().verify(b"a note", &signature));
        assert!(!device(1).public().verify(b"a vote", &signature));
        assert!(!device(1).public().verify(b"", &signature));
        assert!(!device(2).public().verify(b"a note", &signature));
    }

    #[test]
    fn neither_half_is_enough_alone() {
        let (ours, theirs) = (device(1).sign(b"a note"), device(2).sign(b"a note"));
        let public = device(1).public();
        let (ed, ml) = ours.split_at(ED_SIGNATURE);
        let (forged_ed, forged_ml) = theirs.split_at(ED_SIGNATURE);
        // Each half is good by itself, so what refuses the whole is the other one.
        assert!(public.verify_ed(b"a note", ed) && public.verify_ml(b"a note", ml));
        assert!(!public.verify(b"a note", &[ed, forged_ml].concat()));
        assert!(!public.verify(b"a note", &[forged_ed, ml].concat()));
        assert!(!public.verify(b"a note", ed));
        assert!(!public.verify(b"a note", ml));
    }

    #[test]
    fn a_changed_byte_anywhere_is_refused_and_so_is_another_length() {
        let (public, signature) = (device(1).public(), device(1).sign(b"a note"));
        // Every byte where the two halves meet and at the end, where ML-DSA packs its hints; one in 61 between.
        for i in (0..100).chain((100..3300).step_by(61)).chain(3300..SIGNATURE) {
            let mut bad = signature.clone();
            bad[i] ^= 1;
            assert!(!public.verify(b"a note", &bad), "byte {i}");
        }
        for bad in [&signature[1..], &signature[..SIGNATURE - 1], &[&signature[..], b"\0"].concat(), b""] {
            assert!(!public.verify(b"a note", bad));
        }
    }

    #[test]
    fn a_public_key_is_read_as_it_is_written_and_nothing_else_is() {
        let public = device(1).public();
        let text = public.to_base64();
        let read = PublicKey::from_base64(&text).unwrap();
        assert_eq!(read, public);
        assert!(read.verify(b"a note", &device(1).sign(b"a note")));
        for bad in ["", "AAAA", &text[4..], &format!("{text}AAAA"), &format!("{text}\n")] {
            assert_eq!(PublicKey::from_base64(bad), None);
        }
    }

    /// The neutral point as a key: with the loose check, one signature is good for every message.
    #[test]
    fn a_public_key_anyone_can_sign_for_is_refused() {
        let mut bytes = BASE64_STANDARD.decode(device(1).public().to_base64()).unwrap();
        bytes[..ED_PUBLIC].fill(0);
        bytes[0] = 1;
        assert_eq!(PublicKey::from_base64(&BASE64_STANDARD.encode(bytes)), None);
    }

    /// What a phone gives a thread is smaller than what a computer does.
    #[test]
    fn a_small_stack_is_enough() {
        let work = || {
            let key = device(1);
            let public = PublicKey::from_base64(&key.public().to_base64()).unwrap();
            assert!(public.verify(b"a note", &key.sign(b"a note")));
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(work).unwrap().join().unwrap();
    }

    #[test]
    fn a_secret_key_is_never_shown() {
        assert_eq!(format!("{:?}", device(1)), "SecretKey(..)");
    }
}
