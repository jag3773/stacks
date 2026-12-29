//! What an import tells the user, before it as a preview and after it.

use std::collections::BTreeMap;

use logic::{lang::tr, path::VaultPath};

use crate::importers::Diagnostic;

/// Why a record was taken for the source of a note. The strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchedBy {
    FileName,
    Citekey,
    ZoteroLink,
    /// A DOI or an ISBN.
    Identifier,
    Title,
}

impl MatchedBy {
    /// In English, and in French.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            MatchedBy::FileName => ("filename", "nom du fichier"),
            MatchedBy::Citekey => ("citekey property", "propriété de la clé de citation"),
            MatchedBy::ZoteroLink => ("Zotero link", "lien Zotero"),
            MatchedBy::Identifier => ("identifier", "identifiant"),
            MatchedBy::Title => ("title", "titre"),
        }
    }

    pub fn label(self) -> &'static str {
        let (en, fr) = self.names();
        tr(en, fr)
    }

    /// The name in a report, which is in English as the plugin's.
    pub fn written(self) -> &'static str {
        self.names().0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub items: usize,
    /// How many notes each way of matching found.
    pub matched: BTreeMap<MatchedBy, usize>,
    /// Records that look like the double of a note, which has their title. They are not created.
    pub duplicate_records: Vec<DuplicateRecord>,
    /// The citekeys of records without a note, not created: the user asked for none, or the name is taken.
    pub not_created: Vec<String>,
    /// Notes from a group library, which the export of a personal one does not hold.
    pub group_notes: Vec<VaultPath>,
    /// Notes linked to an item the library does not have any more.
    pub missing_from_export: Vec<VaultPath>,
    /// Second notes for one item, to merge by hand.
    pub duplicate_notes: Vec<DuplicateNote>,
    /// Notes whose file name is not the citekey the file gives.
    pub key_changes: Vec<KeyChange>,
    pub repaired_notes: Vec<VaultPath>,
    /// Statuses decided against the rule of a collection: "To read", but already annotated.
    pub status_conflicts: Vec<StatusConflict>,
    pub attachments_not_in_vault: Vec<MissingAttachment>,
    /// Web pages Zotero keeps in its own storage. The vault does not need them.
    pub snapshots_left_in_zotero: usize,
    /// Notes of records whose note in the vault exists: its body is never changed.
    pub notes_not_copied: usize,
    /// The fields not imported, each with the labels of the records that have it.
    pub unmapped: BTreeMap<String, Vec<String>>,
    /// The library's type for each type of the file.
    pub item_types: BTreeMap<String, String>,
    /// The collections of the file, in order.
    pub collections: Vec<String>,
    /// Records with a problem, and others found in reading the file.
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateRecord {
    pub citekey: String,
    pub title: String,
    pub note: VaultPath,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DuplicateNote {
    pub note: VaultPath,
    pub kept: VaultPath,
    pub citekey: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChange {
    pub note: VaultPath,
    pub citekey: String,
    pub renamed: bool,
    /// Why a rename that was asked for is not done.
    pub reason: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusConflict {
    pub note: VaultPath,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingAttachment {
    pub citekey: String,
    /// As the file names it.
    pub path: String,
}
