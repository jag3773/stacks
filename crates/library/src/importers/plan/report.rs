use std::collections::BTreeMap;

use logic::{lang::tr, path::VaultPath};

use crate::importers::Diagnostic;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MatchedBy {
    FileName,
    Citekey,
    ZoteroLink,
    Identifier,
    Title,
}

impl MatchedBy {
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

    pub fn written(self) -> &'static str {
        self.names().0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImportReport {
    pub items: usize,
    pub matched: BTreeMap<MatchedBy, usize>,
    pub duplicate_records: Vec<DuplicateRecord>,
    pub not_created: Vec<String>,
    pub group_notes: Vec<VaultPath>,
    pub missing_from_export: Vec<VaultPath>,
    pub duplicate_notes: Vec<DuplicateNote>,
    pub key_changes: Vec<KeyChange>,
    pub repaired_notes: Vec<VaultPath>,
    pub status_conflicts: Vec<StatusConflict>,
    pub attachments_not_in_vault: Vec<MissingAttachment>,
    pub snapshots_left_in_zotero: usize,
    pub notes_not_copied: usize,
    pub unmapped: BTreeMap<String, Vec<String>>,
    pub item_types: BTreeMap<String, String>,
    pub collections: Vec<String>,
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
    pub path: String,
}
