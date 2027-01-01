//! Wrapping a key for a device: only the holder of its secret key can take it out.
//!
//! X-Wing: X25519 and ML-KEM-768 at once. What is wrapped today stays closed while either of the two holds, so a
//! quantum computer that breaks X25519 one day opens nothing recorded now.

use std::{fmt, io};

use base64::{Engine, prelude::BASE64_STANDARD};
use x_wing::{
    CIPHERTEXT_SIZE, Ciphertext, DecapsulationKeyRejectNonContrib, Decapsulator, ENCAPSULATION_RANDOMNESS_SIZE,
    EncapsulationKey, KeyExport, TryDecapsulate,
};
use zeroize::{Zeroize, Zeroizing};

use super::seal::{self, OVERHEAD};
use crate::doors::Chance;

const LABEL: &[u8] = b"stacks sync v1 wrap";
/// The ciphertext of the exchange, then the sealed key.
const WRAPPED: usize = CIPHERTEXT_SIZE + 32 + OVERHEAD;

/// What others wrap keys with. Written in base64.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicKey(Box<EncapsulationKey>);

impl PublicKey {
    pub fn to_base64(&self) -> String {
        BASE64_STANDARD.encode(self.0.to_bytes())
    }

    /// `None` if it is not one: another length, or numbers ML-KEM does not have.
    pub fn from_base64(text: &str) -> Option<PublicKey> {
        let bytes = BASE64_STANDARD.decode(text).ok()?;
        EncapsulationKey::try_from(bytes.as_slice()).ok().map(|key| PublicKey(Box::new(key)))
    }
}

/// Takes out what was wrapped for this device.
///
/// Of the two ways to read an X-Wing ciphertext, this is the one that refuses an X25519 half that adds nothing (a
/// point of small order, which makes the shared secret zero whatever the key). Such a half would leave ML-KEM alone to
/// hold the door, against the purpose of two; `wrap` never makes one, so only a forger is refused.
pub struct SecretKey(Box<DecapsulationKeyRejectNonContrib>);

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

impl SecretKey {
    pub fn from_seed(mut seed: [u8; 32]) -> SecretKey {
        let key = SecretKey(Box::new(seed.into()));
        seed.zeroize();
        key
    }

    pub fn public(&self) -> PublicKey {
        PublicKey(Box::new(self.0.encapsulation_key().clone()))
    }

    /// The key `wrap` was given, if it was for this device and with the same `context`. Otherwise `None`.
    pub fn unwrap(&self, context: &[u8], wrapped: &str) -> Option<Zeroizing<[u8; 32]>> {
        // Looked at before it is decoded: the text may be of any length.
        if wrapped.len() != WRAPPED.div_ceil(3) * 4 {
            return None;
        }
        let bytes = BASE64_STANDARD.decode(wrapped).ok()?;
        let (ciphertext, sealed) = bytes.split_at_checked(CIPHERTEXT_SIZE)?;
        let shared = self.shared(&Ciphertext::try_from(ciphertext).ok()?)?;
        let clear = Zeroizing::new(seal::open(&wrapping(&shared, context), context, sealed)?);
        let mut key = Zeroizing::new([0; 32]);
        // A length that is not 32 cannot be here, as `wrapped` has the right one: checked all the same.
        (clear.len() == key.len()).then(|| key.copy_from_slice(&clear))?;
        Some(key)
    }

    fn shared(&self, ciphertext: &Ciphertext) -> Option<Zeroizing<[u8; 32]>> {
        let mut shared = self.0.try_decapsulate(ciphertext).ok()?;
        let copy = Zeroizing::new(shared.0);
        shared.0.zeroize();
        Some(copy)
    }
}

/// Wraps `key` for the device whose public key is `to`. `context` says what the key is for; it is not secret, and is
/// needed again to take it out.
pub fn wrap(to: &PublicKey, chance: &dyn Chance, context: &[u8], key: &[u8; 32]) -> io::Result<String> {
    let (ciphertext, shared) = encapsulate(to, chance)?;
    let sealed = seal::seal(&wrapping(&shared, context), chance, context, key)?;
    Ok(BASE64_STANDARD.encode([&ciphertext[..], &sealed].concat()))
}

/// A secret only the holder of `to` can find again, and the ciphertext to find it with.
///
/// The chance is drawn here, in full, and then handed over. The crate would rather draw it itself, but from a source
/// that cannot fail: one that could only answer a failure by stopping the program, or by giving weak bytes.
fn encapsulate(to: &PublicKey, chance: &dyn Chance) -> io::Result<(Ciphertext, Zeroizing<[u8; 32]>)> {
    let mut drawn = Zeroizing::new([0; ENCAPSULATION_RANDOMNESS_SIZE]);
    chance.fill(&mut *drawn)?;
    let (ciphertext, mut shared) = to.0.encapsulate_deterministic((&*drawn).into());
    let copy = Zeroizing::new(shared.0);
    shared.0.zeroize();
    Ok((ciphertext, copy))
}

/// The key that seals, for one exchange and one context. X-Wing already mixes the public key and the ciphertext in.
fn wrapping(shared: &[u8; 32], context: &[u8]) -> Zeroizing<[u8; 32]> {
    Zeroizing::new(seal::derive(shared, LABEL, context))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        crypto::seal::sha256,
        testing::{NoChance, SeededChance},
    };

    const KEY: [u8; 32] = [42; 32];

    fn device(n: u8) -> SecretKey {
        SecretKey::from_seed([n; 32])
    }

    fn hex<const N: usize>(text: &str) -> [u8; N] {
        std::array::from_fn(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
    }

    struct Given([u8; 64]);

    impl Chance for Given {
        fn fill(&self, bytes: &mut [u8]) -> io::Result<()> {
            bytes.copy_from_slice(&self.0);
            Ok(())
        }
    }

    /// The first two vectors of draft-connolly-cfrg-xwing-kem. The long values are here as their SHA-256.
    #[test]
    fn the_exchange_gives_the_published_examples() {
        for (seed, chance, shared, public, ciphertext) in [
            (
                "7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef26",
                "3cb1eea988004b93103cfb0aeefd2a686e01fa4a58e8a3639ca8a1e3f9ae57e2\
                 35b8cc873c23dc62b8d260169afa2f75ab916a58d974918835d25e6a435085b2",
                "d2df0522128f09dd8e2c92b1e905c793d8f57a54c3da25861f10bf4ca613e384",
                "2e816deebcd76c5c80d0cd2d174478871658e8e2ff42bc9d4a6e486372e856bb",
                "17cd532d657e44c897ca6583e548a5424fc70bf54f99515a4d2bcf99e3469f33",
            ),
            (
                "badfd6dfaac359a5efbb7bcc4b59d538df9a04302e10c8bc1cbf1a0b3a5120ea",
                "17cda7cfad765f5623474d368ccca8af0007cd9f5e4c849f167a580b14aabdef\
                 aee7eef47cb0fca9767be1fda69419dfb927e9df07348b196691abaeb580b32d",
                "f2e86241c64d60f6649fbc6c5b7d17180b780a3f34355e64a85749949c45f150",
                "c42ba5f8430d7d2c83739338203819f090e8303ce9c8b02107c272bfa5376916",
                "1661ea86d608a1924ba30840cb0a65f13ae051e3aec9cf0f064efc0bc92f2154",
            ),
        ] {
            let secret = SecretKey::from_seed(hex(seed));
            assert_eq!(sha256(&secret.public().0.to_bytes()).to_string(), public);
            let (sent, made) = encapsulate(&secret.public(), &Given(hex(chance))).unwrap();
            assert_eq!(sha256(&sent).to_string(), ciphertext);
            assert_eq!(*made, hex::<32>(shared));
            assert_eq!(*secret.shared(&sent).unwrap(), hex::<32>(shared));
        }
    }

    #[test]
    fn a_wrapped_key_comes_out_for_its_device_only_and_in_its_context_only() {
        let wrapped = wrap(&device(1).public(), &SeededChance::new(1), b"epoch 2", &KEY).unwrap();
        assert_eq!(device(1).unwrap(b"epoch 2", &wrapped).as_deref(), Some(&KEY));
        assert!(device(2).unwrap(b"epoch 2", &wrapped).is_none());
        assert!(device(1).unwrap(b"epoch 3", &wrapped).is_none());
        assert!(device(1).unwrap(b"", &wrapped).is_none());
    }

    #[test]
    fn a_changed_byte_anywhere_is_refused() {
        let secret = device(1);
        let wrapped = wrap(&secret.public(), &SeededChance::new(1), b"c", &KEY).unwrap();
        let bytes = BASE64_STANDARD.decode(&wrapped).unwrap();
        assert_eq!(bytes.len(), WRAPPED);
        // Every byte of the X25519 half and of the sealed key, and some of the long ML-KEM half.
        for i in (0..1088).step_by(97).chain(1087..WRAPPED) {
            let mut bad = bytes.clone();
            bad[i] ^= 1;
            assert!(secret.unwrap(b"c", &BASE64_STANDARD.encode(bad)).is_none(), "byte {i}");
        }
        for bad in ["", "AAAA", &wrapped[4..], &format!("{wrapped}AAAA"), &"*".repeat(wrapped.len())] {
            assert!(secret.unwrap(b"c", bad).is_none());
        }
    }

    /// Knowing the X25519 half of the exchange is not enough, and neither is knowing the ML-KEM half: change one, keep
    /// the other, and the shared secret is another.
    #[test]
    fn neither_half_of_the_exchange_makes_the_secret_alone() {
        let secret = device(1);
        let chance: [u8; 64] = std::array::from_fn(|i| i as u8);
        let (sent, shared) = encapsulate(&secret.public(), &Given(chance)).unwrap();
        let other: [u8; 64] = std::array::from_fn(|i| 200 - i as u8);
        let (other_sent, other_shared) = encapsulate(&secret.public(), &Given(other)).unwrap();
        for (ml_kem, x25519) in [(&sent, &other_sent), (&other_sent, &sent)] {
            let mut mixed = *ml_kem;
            mixed[1088..].copy_from_slice(&x25519[1088..]);
            let found = secret.shared(&mixed).unwrap();
            assert!(*found != *shared && *found != *other_shared);
        }
    }

    #[test]
    fn an_x25519_half_that_adds_nothing_is_refused() {
        let secret = device(1);
        let (mut sent, _) = encapsulate(&secret.public(), &SeededChance::new(1)).unwrap();
        sent[1088..].fill(0);
        assert!(secret.shared(&sent).is_none());
    }

    #[test]
    fn a_public_key_is_read_as_it_is_written_and_nothing_else_is() {
        let public = device(1).public();
        let text = public.to_base64();
        assert_eq!(PublicKey::from_base64(&text), Some(public));
        let out_of_range = BASE64_STANDARD.encode([255; 1216]);
        for bad in ["", "AAAA", &text[4..], &format!("{text}AAAA"), &format!(" {text}"), &out_of_range] {
            assert_eq!(PublicKey::from_base64(bad), None);
        }
    }

    #[test]
    fn nothing_is_wrapped_without_chance() {
        assert!(wrap(&device(1).public(), &NoChance, b"c", &KEY).is_err());
        assert!(
            encapsulate(&device(1).public(), &NoChance).is_err(),
            "the exchange fails by itself, not only the sealing"
        );
    }

    /// What a phone gives a thread is smaller than what a computer does.
    #[test]
    fn a_small_stack_is_enough() {
        let work = || {
            let secret = device(1);
            let wrapped = wrap(&secret.public(), &SeededChance::new(1), b"c", &KEY).unwrap();
            assert_eq!(secret.unwrap(b"c", &wrapped).as_deref(), Some(&KEY));
        };
        std::thread::Builder::new().stack_size(1 << 20).spawn(work).unwrap().join().unwrap();
    }

    #[test]
    fn a_secret_key_is_never_shown() {
        assert_eq!(format!("{:?}", device(1)), "SecretKey(..)");
    }
}
