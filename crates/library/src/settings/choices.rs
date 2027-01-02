use std::collections::BTreeMap;

use logic::lang::tr;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    pub automations: bool,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum CollectionRule {
    Collection,
    Status { status: String },
    Drop,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportChoices {
    pub export_path: String,
    pub collections: BTreeMap<String, CollectionRule>,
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

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SentRecord {
    pub file: String,
    pub attachment: String,
    pub note: String,
    pub vault_hash: String,
    pub external_hash: String,
    #[serde(serialize_with = "whole")]
    pub external_size: f64,
    #[serde(serialize_with = "whole")]
    pub external_mtime: f64,
    pub sent_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub returned_at: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

pub fn whole<S: Serializer>(n: &f64, to: S) -> Result<S::Ok, S::Error> {
    if n.fract() == 0. && n.abs() < 1e15 { to.serialize_i64(*n as i64) } else { to.serialize_f64(*n) }
}
