//! The research library: one Markdown note for each source, and what fills, files, cites and checks
//! them. Ported from the Stacks plugin for Obsidian; it shares the plugin's note format, so both can
//! work on one vault.
//!
//! Pure of any system: the vault, the network, the clock and the computer come through the traits of
//! `traits`. It is async and brings no runtime.

#![cfg_attr(test, allow(clippy::disallowed_methods))] // tests build their own folders

pub mod annotations;
pub mod attachments;
pub mod automatic;
pub mod bases;
pub mod batch;
pub mod batch_actions;
pub mod bibliography;
pub mod citation;
pub mod citations;
pub mod cite;
pub mod citekey;
pub mod completion;
pub mod csl;
pub mod duplicates;
pub mod export;
pub mod extract;
pub mod field_map;
pub mod file_import;
pub mod formats;
pub mod fulltext;
pub mod health;
pub mod identifiers;
pub mod importers;
pub mod inbox;
pub mod js;
pub mod kindle;
pub mod library;
pub mod links;
pub mod maintenance;
pub mod manual;
pub mod merge;
pub mod metadata;
pub mod names;
pub mod network;
pub mod pdf;
pub mod pdf_front;
pub mod properties;
pub mod roundtrip;
pub mod settings;
pub mod template;
pub mod text;
pub mod traits;
pub mod zotero;
pub mod zotero_import;
