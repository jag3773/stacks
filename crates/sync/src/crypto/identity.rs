//! A device's own keys, and the name they give it.

use std::{fmt, fmt::Write, io};

use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, ZeroizeOnDrop};

use super::{kem, seal::Hasher, sign};
use crate::{
    doors::Chance,
    model::{DeviceId, Member},
};

/// All a device must keep to be itself: every key it has is made from these. Written in hexadecimal.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
pub struct Seeds {
    #[serde(with = "secret_hex")]
    pub ed: [u8; 32],
    #[serde(with = "secret_hex")]
    pub ml: [u8; 32],
    #[serde(with = "secret_hex")]
    pub kem: [u8; 32],
}

impl fmt::Debug for Seeds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Seeds(..)")
    }
}

impl Seeds {
    /// A new device. Without chance there is none: seeds half drawn are wiped, and not given.
    pub fn new(chance: &dyn Chance) -> io::Result<Seeds> {
        let mut seeds = Seeds { ed: [0; 32], ml: [0; 32], kem: [0; 32] };
        for seed in [&mut seeds.ed, &mut seeds.ml, &mut seeds.kem] {
            chance.fill(seed)?;
        }
        Ok(seeds)
    }
}

/// The keys at work. Making them from the seeds takes a moment: once a run is enough.
#[derive(Debug)]
pub struct Identity {
    pub id: DeviceId,
    pub sign: sign::SecretKey,
    pub kem: kem::SecretKey,
}

impl Identity {
    pub fn of(seeds: &Seeds) -> Identity {
        let sign = sign::SecretKey::from_seeds(seeds.ed, seeds.ml);
        let kem = kem::SecretKey::from_seed(seeds.kem);
        let id = device_id(&sign.public().to_base64(), &kem.public().to_base64());
        Identity { id, sign, kem }
    }

    /// This device as the others will know it, let in by entry `since`.
    pub fn member(&self, name: &str, since: u64) -> Member {
        Member {
            id: self.id,
            name: name.into(),
            sign: self.sign.public().to_base64(),
            kem: self.kem.public().to_base64(),
            since,
            until: None,
        }
    }
}

/// The name of the device that has these public keys, in base64. No other pair gives the same one: the length of each
/// is counted too, so that no end of the first can pass for the start of the second.
pub fn device_id(sign: &str, kem: &str) -> DeviceId {
    let mut hasher = Hasher::new();
    hasher.update(b"stacks device v1");
    for key in [sign, kem] {
        hasher.update(&(key.len() as u64).to_le_bytes());
        hasher.update(key.as_bytes());
    }
    hasher.finish()
}

/// A secret as 64 hexadecimal digits. The text in between is wiped, unlike what `Hash` would leave.
mod secret_hex {
    use serde::{Deserializer, Serializer, de::Error};
    use zeroize::Zeroizing;

    use super::*;

    pub fn serialize<S: Serializer>(secret: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        // Room for the whole at once: a text that grows would leave copies behind.
        let mut text = Zeroizing::new(String::with_capacity(64));
        for byte in secret {
            write!(text, "{byte:02x}").map_err(serde::ser::Error::custom)?;
        }
        s.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        let text = Zeroizing::new(String::deserialize(d)?);
        // The text stays out of the message: it may be most of a secret.
        let mut hash: crate::model::Hash = text.parse().map_err(D::Error::custom)?;
        let secret = hash.0;
        hash.0.zeroize();
        Ok(secret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{NoChance, SeededChance};

    fn seeds(n: u64) -> Seeds {
        Seeds::new(&SeededChance::new(n)).unwrap()
    }

    #[test]
    fn the_same_seeds_are_the_same_device() {
        let (one, again, other) = (Identity::of(&seeds(1)), Identity::of(&seeds(1)), Identity::of(&seeds(2)));
        assert_eq!(one.member("Laptop", 3), again.member("Laptop", 3));
        assert_ne!(one.id, other.id);
    }

    #[test]
    fn each_key_has_its_own_seed() {
        let seeds = seeds(1);
        assert!(seeds.ed != seeds.ml && seeds.ml != seeds.kem && seeds.ed != seeds.kem);
        assert!([seeds.ed, seeds.ml, seeds.kem].iter().all(|seed| *seed != [0; 32]));
    }

    #[test]
    fn a_member_is_named_after_the_keys_it_gives_and_they_work() {
        let identity = Identity::of(&seeds(1));
        let member = identity.member("Laptop", 3);
        assert_eq!((member.name.as_str(), member.since, member.until), ("Laptop", 3, None));
        assert_eq!(member.id, device_id(&member.sign, &member.kem));
        let public = sign::PublicKey::from_base64(&member.sign).unwrap();
        assert!(public.verify(b"a note", &identity.sign.sign(b"a note")));
        let public = kem::PublicKey::from_base64(&member.kem).unwrap();
        let wrapped = kem::wrap(&public, &SeededChance::new(9), b"c", &[42; 32]).unwrap();
        assert_eq!(identity.kem.unwrap(b"c", &wrapped).as_deref(), Some(&[42; 32]));
    }

    /// Computed apart, with Python's `hashlib`.
    #[test]
    fn the_name_of_a_device_never_changes() {
        let expected = "ff88135c01ff96bcdd08356e6caeeb4c1774f310062737dbd89bd673cb191e43";
        assert_eq!(device_id("sign", "kem").to_string(), expected);
    }

    #[test]
    fn a_name_depends_on_where_one_key_ends_and_the_other_starts() {
        assert_ne!(device_id("ab", "c"), device_id("a", "bc"));
        assert_ne!(device_id("a", "b"), device_id("b", "a"));
    }

    #[test]
    fn seeds_are_read_as_they_are_written_and_a_bad_text_is_not_repeated() {
        let text = serde_json::to_string(&seeds(1)).unwrap();
        assert!(serde_json::from_str::<Seeds>(&text).unwrap() == seeds(1));
        let cut = text.replacen(&text[7..9], "", 1);
        let error = serde_json::from_str::<Seeds>(&cut).err().unwrap().to_string();
        assert!(!error.contains(&text[20..30]), "{error}");
    }

    #[test]
    fn there_is_no_device_without_chance() {
        assert!(Seeds::new(&NoChance).is_err());
    }

    #[test]
    fn a_secret_is_never_shown() {
        assert_eq!(format!("{:?}", seeds(1)), "Seeds(..)");
        let shown = format!("{:?}", Identity::of(&seeds(1)));
        assert!(shown.ends_with("sign: SecretKey(..), kem: SecretKey(..) }"), "{shown}");
    }
}
