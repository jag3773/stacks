#![cfg_attr(test, allow(clippy::disallowed_methods, reason = "tests build their own folders"))]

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
