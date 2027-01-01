//! Pure functions: they read and return values, never touch the disk, a window or gpui.
//! Everything here is unit-tested in its own module.

#![cfg_attr(test, allow(clippy::disallowed_methods))] // tests build their own folders

pub mod base;
pub mod block;
pub mod commands;
pub mod daily;
pub mod dates;
pub mod diagram;
pub mod dock;
pub mod documents;
pub mod embed;
pub mod files;
pub mod formula;
pub mod front;
pub mod graph;
pub mod health;
pub mod history;
pub mod import;
pub mod kanban;
pub mod lang;
pub mod layout;
pub mod layouts;
pub mod library;
pub mod markdown;
pub mod merge;
pub mod mermaid;
pub mod moment;
pub mod net;
pub mod note;
pub mod obsidian;
pub mod path;
pub mod prefs;
pub mod rank;
pub mod recall;
pub mod relation;
pub mod richtext;
pub mod rows;
pub mod search;
pub mod sharing;
pub mod state;
pub mod sync;
pub mod table;
pub mod tree;
pub mod uml;
pub mod undo;
pub mod vaults;
pub mod vim;
pub mod wiki;
pub mod xml;
pub mod zoom;
