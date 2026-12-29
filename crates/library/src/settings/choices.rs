//! The settings that are more than a text, a list or a switch.

use std::collections::BTreeMap;

use logic::lang::tr;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

/// What only the app has, in a settings file it shares with the plugin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// The app files, completes and exports by itself. Off, only the user's commands act.
    pub automations: bool,
    /// The path of the bibliography file once it is the app's own: the app made it, or the user agreed to replace
    /// what was there. A file at another path is not replaced without asking. The settings are synced: nothing
    /// here changes with each export, or two computers would be in conflict.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exported: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for App {
    fn default() -> Self {
        App { automations: true, exported: String::new(), extra: Map::new() }
    }
}

/// The format of the bibliography file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BibFormat {
    CslJson,
    #[serde(rename = "biblatex")]
    BibLatex,
    #[serde(rename = "bibtex")]
    BibTex,
}

impl BibFormat {
    pub const ALL: [BibFormat; 3] = [BibFormat::CslJson, BibFormat::BibLatex, BibFormat::BibTex];

    pub fn label(self) -> &'static str {
        match self {
            BibFormat::CslJson => "CSL-JSON (Pandoc, Quarto, Zotero)",
            BibFormat::BibLatex => "BibLaTeX",
            BibFormat::BibTex => "BibTeX",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            BibFormat::CslJson => "json",
            _ => "bib",
        }
    }
}

/// How the command that inserts a citation writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CiteFormat {
    Wikilink,
    Pandoc,
    Both,
}

impl CiteFormat {
    pub const ALL: [CiteFormat; 3] = [CiteFormat::Wikilink, CiteFormat::Pandoc, CiteFormat::Both];

    pub fn label(self) -> &'static str {
        match self {
            CiteFormat::Wikilink => tr("Link: [[citekey]]", "Lien : [[clé]]"),
            CiteFormat::Pandoc => tr("Pandoc: [@citekey]", "Pandoc : [@clé]"),
            CiteFormat::Both => tr("Both: [@citekey] [[citekey]]", "Les deux : [@clé] [[clé]]"),
        }
    }
}

/// What an import makes of a collection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CollectionRule {
    Collection,
    /// Its items take this status.
    Status {
        status: String,
    },
    Drop,
}

/// The choices of an import.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportChoices {
    pub export_path: String,
    /// The rule of each collection, by name.
    pub collections: BTreeMap<String, CollectionRule>,
    /// One rule a line: "Own = owned: true", "Reviewed-in-* = status: processed".
    pub tag_rules: String,
    pub fallback_status: String,
    pub annotated_status: String,
    pub automatic_tags: bool,
    pub create_missing: bool,
    pub rename_to_current_keys: bool,
    pub zotero_wins: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for ImportChoices {
    fn default() -> Self {
        ImportChoices {
            export_path: String::new(),
            collections: BTreeMap::new(),
            tag_rules: String::new(),
            fallback_status: String::new(),
            annotated_status: String::new(),
            automatic_tags: true,
            create_missing: true,
            rename_to_current_keys: false,
            zotero_wins: false,
            extra: Map::new(),
        }
    }
}

/// What Stacks sent to the tablet folder, so that a file that comes back can be matched and checked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SentRecord {
    /// Its name in the tablet folder.
    pub file: String,
    /// The attachment it came from; follows renames.
    pub attachment: String,
    /// The source's note.
    pub note: String,
    /// SHA-256 of the vault's copy at the last sync: another value means it changed in the vault.
    pub vault_hash: String,
    /// SHA-256 of the tablet's copy at the last sync: another value means it came back changed.
    pub external_hash: String,
    /// The size and time of the tablet's copy at the last sync, to skip files that did not change.
    #[serde(serialize_with = "whole")]
    pub external_size: f64,
    #[serde(serialize_with = "whole")]
    pub external_mtime: f64,
    /// When it was sent, and when it last came back: `2026-01-31T09:05:00.000Z`.
    pub sent_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returned_at: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A number written as JavaScript does: `365`, never `365.0`.
pub fn whole<S: Serializer>(n: &f64, to: S) -> Result<S::Ok, S::Error> {
    if n.fract() == 0. && n.abs() < 1e15 { to.serialize_i64(*n as i64) } else { to.serialize_f64(*n) }
}
