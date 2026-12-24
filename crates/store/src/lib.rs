//! The vault on disk: the only crate that writes the user's files, and the index that makes them quick to query.

// This crate and `platform` are where files are written (AGENTS.md, rule 2).
#![allow(clippy::disallowed_methods)]

pub mod vault;
