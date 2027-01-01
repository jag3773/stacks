//! A vault folder of this computer, kept in sync. The engine of `crates/sync` asks for a folder, a bucket, a memory, a
//! keychain, a clock and chance; here they are the disk through `store`, HTTPS through `platform`, SQLite and the
//! system's own. `stacks-sync` and the app both run what is here, so there is one way to sync.

#![cfg_attr(test, allow(clippy::disallowed_methods))] // tests build their own folders

mod clock;
mod folder;
mod folder_bucket;
mod keys;
pub mod live;
pub mod settings;
pub mod setup;
mod state;
mod web;

pub use crate::{
    clock::{SystemChance, SystemClock},
    folder::VaultFolder,
    folder_bucket::FolderBucket,
    keys::Keys,
    state::SavedState,
    web::Web,
};
