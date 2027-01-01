//! The vault on disk: the only crate that writes the user's files, and the index that makes them quick to query.

// This crate and `platform` are where files are written (AGENTS.md, rule 2).
#![allow(clippy::disallowed_methods)]

pub mod clean;
mod error;
mod files;
pub mod fs;
mod headings;
pub mod index;
pub mod keep;
mod listing;
pub mod policy;
pub mod relink;
pub mod shared;
mod stamp;
pub mod swap;
pub mod synced;
pub mod trash;
pub mod vault;
pub mod walk;
pub mod watch;

pub use error::StoreError;
pub use files::{Expect, Vault};
pub use index::Index;
pub use listing::Child;
pub use logic::path::VaultPath;
pub use policy::{Profile, ScanPolicy, Verdict};
pub use stamp::Stamp;
