//! Sealing: a secret key, and bytes no one without it can read or change. Also the SHA-256 that names things.
//!
//! XChaCha20-Poly1305. Its nonce is long enough to be drawn at random for every object a vault will ever have, so no
//! device has to remember a counter, which a lost state would set back. Each purpose has its own key, and each object
//! is tied to its vault and its place: none can stand for another.

use std::{fmt, io};

use chacha20poly1305::{AeadInOut, KeyInit, Tag, XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use sha2_next::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use crate::{
    doors::Chance,
    model::{Hash, VaultId},
};

const NONCE: usize = 24;
const TAG: usize = 16;

/// What sealing adds to the clear bytes: the nonce before them, the tag after.
pub const OVERHEAD: usize = NONCE + TAG;

/// What a key seals. The key of one opens nothing of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Log,
    Snapshot,
    Piece,
    /// The two messages of a pairing.
    Ask,
    Grant,
}

impl Purpose {
    /// Part of every key and of every sealed object: it can never change.
    fn label(self) -> &'static [u8] {
        match self {
            Purpose::Log => b"stacks sync v1 log",
            Purpose::Snapshot => b"stacks sync v1 snapshot",
            Purpose::Piece => b"stacks sync v1 piece",
            Purpose::Ask => b"stacks sync v1 ask",
            Purpose::Grant => b"stacks sync v1 grant",
        }
    }
}

/// A key for one purpose in one vault.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Key {
    secret: [u8; 32],
    /// The purpose and the vault, checked with each object.
    #[zeroize(skip)]
    scope: Vec<u8>,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    /// `secret` is the vault key of an epoch, or what a pairing has in common. It must be as good as chance.
    pub fn derive(secret: &[u8; 32], vault: &VaultId, purpose: Purpose) -> Key {
        let salt = vault.0.0;
        // The vault has a fixed length and comes last: no other purpose and vault make the same bytes.
        let scope = [purpose.label(), b"\0", &salt].concat();
        Key { secret: derive(secret, &salt, purpose.label()), scope }
    }

    /// The nonce, the sealed bytes and the tag. `place` says where the object is: it opens with the same one only.
    pub fn seal(&self, chance: &dyn Chance, place: &[u8], clear: &[u8]) -> io::Result<Vec<u8>> {
        seal(&self.secret, chance, &self.at(place), clear)
    }

    /// `None`: another key sealed it, for another place, or a byte of it changed. Which one cannot be told.
    pub fn open(&self, place: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        open(&self.secret, &self.at(place), sealed)
    }

    fn at(&self, place: &[u8]) -> Vec<u8> {
        [&self.scope, place].concat()
    }
}

/// HKDF-SHA256. The secret can be uneven; the key that comes out is not.
pub(super) fn derive(secret: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut key = [0; 32];
    Hkdf::<Sha256>::new(Some(salt), secret).expand(info, &mut key).expect("32 bytes are one block of HKDF");
    key
}

/// `tied` is not in the result, and must be given again to open it.
pub(super) fn seal(key: &[u8; 32], chance: &dyn Chance, tied: &[u8], clear: &[u8]) -> io::Result<Vec<u8>> {
    let mut nonce = XNonce::default();
    chance.fill(&mut nonce)?;
    // Room for the whole at once: a buffer that grows would leave copies of the clear bytes behind.
    let mut sealed = Vec::with_capacity(clear.len() + OVERHEAD);
    sealed.extend_from_slice(&nonce);
    sealed.extend_from_slice(clear);
    let tag = XChaCha20Poly1305::new(key.into())
        .encrypt_inout_detached(&nonce, tied, (&mut sealed[NONCE..]).into())
        .map_err(|_| io::Error::other("too long to seal"))?;
    sealed.extend_from_slice(&tag);
    Ok(sealed)
}

pub(super) fn open(key: &[u8; 32], tied: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, rest) = sealed.split_at_checked(NONCE)?;
    let (body, tag) = rest.split_at_checked(rest.len().checked_sub(TAG)?)?;
    let (nonce, tag) = (XNonce::try_from(nonce).ok()?, Tag::try_from(tag).ok()?);
    let mut clear = Zeroizing::new(body.to_vec());
    // The tag is checked before anything is deciphered.
    XChaCha20Poly1305::new(key.into()).decrypt_inout_detached(&nonce, tied, clear.as_mut_slice().into(), &tag).ok()?;
    Some(std::mem::take(&mut *clear))
}

pub fn sha256(bytes: &[u8]) -> Hash {
    Hash(Sha256::digest(bytes).into())
}

/// The SHA-256 of what comes in parts.
#[derive(Clone, Default)]
pub struct Hasher(Sha256);

impl Hasher {
    pub fn new() -> Hasher {
        Hasher::default()
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    pub fn finish(self) -> Hash {
        Hash(self.0.finalize().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NoChance, SeededChance};

    const VAULT: VaultId = VaultId(Hash([9; 32]));

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    /// Chance that gives these bytes, as a published example has them.
    struct Given(Vec<u8>);

    impl Chance for Given {
        fn fill(&self, bytes: &mut [u8]) -> io::Result<()> {
            bytes.copy_from_slice(&self.0);
            Ok(())
        }
    }

    /// Appendix A.3.1 of draft-irtf-cfrg-xchacha.
    #[test]
    fn sealing_gives_the_published_example() {
        let key: [u8; 32] = std::array::from_fn(|i| 0x80 + i as u8);
        let nonce: Vec<u8> = (0x40..0x58).collect();
        let tied = hex("50515253c0c1c2c3c4c5c6c7");
        let clear = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, \
            sunscreen would be it.";
        let expected = [
            nonce.clone(),
            hex("bd6d179d3e83d43b9576579493c0e939572a1700252bfaccbed2902c21396cbb731c7f1b0b4aa6440bf3a82f4eda7e39"),
            hex("ae64c6708c54c216cb96b72e1213b4522f8c9ba40db5d945b11b69b982c1bb9e3f3fac2bc369488f76b2383565d3fff9"),
            hex("21f9664c97637da9768812f615c68b13b52ec0875924c1c7987947deafd8780acf49"),
        ]
        .concat();
        assert_eq!(seal(&key, &Given(nonce), &tied, clear).unwrap(), expected);
        assert_eq!(open(&key, &tied, &expected).unwrap(), clear);
    }

    /// Computed apart, with Python's `hmac`: a vault sealed today must open with every later version.
    #[test]
    fn the_key_of_each_purpose_never_changes() {
        for (purpose, expected) in [
            (Purpose::Log, "7d61a0f405f8c9a96e4e8e87144be550537888905e2f33ad222709a44bbdbd9c"),
            (Purpose::Snapshot, "d7091c444c0094821a09d25d0cf2d2cd09c925219dbe170284060162ccd6d2e4"),
            (Purpose::Piece, "3e86e776eecfe0f9a664ecbb5221f6bc06d5ee4678ce2a46014df022be601c4f"),
            (Purpose::Ask, "a75ea04bfdd4309dcad07307d27e655fc6b583fbe6a0b27b0cf3d41c4efa64a1"),
            (Purpose::Grant, "491598e2736a66554448d73cd4d1cd890a45520bb255cafa6c4de8eab9e0151b"),
        ] {
            assert_eq!(Key::derive(&[7; 32], &VAULT, purpose).secret.to_vec(), hex(expected), "{purpose:?}");
        }
    }

    #[test]
    fn what_is_sealed_opens_and_is_40_bytes_longer() {
        let (key, chance) = (Key::derive(&[7; 32], &VAULT, Purpose::Piece), SeededChance::new(1));
        for clear in [&b""[..], b"a", &[5; 100_000]] {
            let sealed = key.seal(&chance, b"here", clear).unwrap();
            assert_eq!(sealed.len(), clear.len() + OVERHEAD);
            assert_eq!(key.open(b"here", &sealed).unwrap(), clear);
        }
    }

    #[test]
    fn the_same_bytes_sealed_twice_look_different() {
        let (key, chance) = (Key::derive(&[7; 32], &VAULT, Purpose::Piece), SeededChance::new(1));
        assert_ne!(key.seal(&chance, b"", b"same").unwrap(), key.seal(&chance, b"", b"same").unwrap());
    }

    #[test]
    fn a_changed_byte_anywhere_is_refused_and_so_is_every_shorter_or_longer_text() {
        let key = Key::derive(&[7; 32], &VAULT, Purpose::Log);
        let sealed = key.seal(&SeededChance::new(1), b"1", b"a note").unwrap();
        for i in 0..sealed.len() {
            let mut bad = sealed.clone();
            bad[i] ^= 1;
            assert_eq!(key.open(b"1", &bad), None, "byte {i}");
            assert_eq!(key.open(b"1", &sealed[..i]), None, "{i} bytes");
        }
        assert_eq!(key.open(b"1", &[&sealed[..], b"\0"].concat()), None);
    }

    #[test]
    fn another_place_purpose_vault_or_secret_is_refused() {
        let key = Key::derive(&[7; 32], &VAULT, Purpose::Log);
        let sealed = key.seal(&SeededChance::new(1), b"1", b"a note").unwrap();
        for place in [&b"2"[..], b"", b"11"] {
            assert_eq!(key.open(place, &sealed), None);
        }
        for purpose in [Purpose::Snapshot, Purpose::Piece, Purpose::Ask, Purpose::Grant] {
            assert_eq!(Key::derive(&[7; 32], &VAULT, purpose).open(b"1", &sealed), None);
        }
        assert_eq!(Key::derive(&[7; 32], &VaultId(Hash([8; 32])), Purpose::Log).open(b"1", &sealed), None);
        assert_eq!(Key::derive(&[6; 32], &VAULT, Purpose::Log).open(b"1", &sealed), None);
    }

    /// The key alone would do: this holds even if two scopes ever had the same key.
    #[test]
    fn the_purpose_and_the_vault_are_checked_apart_from_the_key() {
        let key = Key::derive(&[7; 32], &VAULT, Purpose::Log);
        let sealed = key.seal(&SeededChance::new(1), b"1", b"a note").unwrap();
        for scope in [
            Key::derive(&[7; 32], &VAULT, Purpose::Piece).scope.clone(),
            Key::derive(&[7; 32], &VaultId(Hash([8; 32])), Purpose::Log).scope.clone(),
        ] {
            assert_eq!(Key { secret: key.secret, scope }.open(b"1", &sealed), None);
        }
    }

    #[test]
    fn nothing_is_sealed_without_chance() {
        assert!(Key::derive(&[7; 32], &VAULT, Purpose::Log).seal(&NoChance, b"1", b"a note").is_err());
    }

    #[test]
    fn a_key_is_never_shown() {
        assert_eq!(format!("{:?}", Key::derive(&[7; 32], &VAULT, Purpose::Log)), "Key(..)");
    }

    #[test]
    fn a_hash_is_the_same_in_one_go_and_in_parts() {
        let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").to_string(), expected);
        let mut hasher = Hasher::new();
        hasher.update(b"a");
        hasher.update(b"bc");
        assert_eq!(hasher.finish().to_string(), expected);
    }
}
