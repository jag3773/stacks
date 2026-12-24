//! The vault on disk: the only crate that writes the user's files.

// This crate and `platform` are where files are written (AGENTS.md, rule 2).
#![allow(clippy::disallowed_methods)]

pub mod clean;
pub mod fs;
pub mod policy;
pub mod vault;
