//! The cryptography of sync: what seals, what wraps a key for a device, what signs, and a device's own keys. Nothing
//! else in the crate touches an algorithm.

pub mod identity;
pub mod kem;
pub mod seal;
pub mod sign;
