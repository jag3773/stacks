//! The dialogs of the research library. Each keeps what it shows and says what to do by its events; the shell asks
//! the library (`shell/library_*.rs`).

pub mod add;
pub mod ask;
mod cite_list;
pub mod cite_suggest;
pub mod conflict;
pub mod dialog;
pub mod find_pdf;
pub mod import;
mod import_file;
mod import_preview;
mod import_rules;
pub mod inbox;
pub mod lines;
pub mod new_reference;
pub mod report;
