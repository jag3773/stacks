//! Sync: one vault on several devices, through a bucket that sees neither names nor contents.
//!
//! The bucket holds a numbered log, and every device is its client. This crate reads the log, compares it with a
//! folder, and says what goes which way. It reaches the folder, the bucket, its own state, the keys, the clock and
//! chance through the traits of `doors`, as `library` does: a computer, a phone and a browser each give their own,
//! and share everything else. `crates/replica` has those of a computer.
//!
//! No runtime is needed: `futures::executor::block_on` on a thread that may wait will do.

#![cfg_attr(test, allow(clippy::disallowed_methods))] // tests build their own folders

pub mod bucket;
pub mod crypto;
pub mod doors;
pub mod engine;
mod error;
pub mod log;
pub mod model;
pub mod pairing;
mod signed;
pub mod snapshot;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use error::{BucketError, FolderError, SyncError};
pub use model::{Changes, Epoch, Hash, Head, Member, ObjectName, Piece, Roster, Row, Saved, Secrets, VaultId, Version};
