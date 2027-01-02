mod adopt;
mod change;
mod choices;
mod read;

use std::collections::BTreeMap;

use logic::path::VaultPath;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub use choices::{App, BibFormat, CiteFormat, CollectionRule, ImportChoices, SentRecord};

use crate::{
    attachments::DEFAULT_FORMATS,
    js::trim,
    properties::{PropertyKey, PropertyNames},
    traits::{LibraryError, VaultAccess},
};

pub const SETTINGS_PATH: &str = ".stacks/library.json";
pub const PLUGIN_FOLDER: &str = ".obsidian/plugins/stacks";
pub const PLUGIN_SETTINGS_PATH: &str = ".obsidian/plugins/stacks/data.json";

pub const DEFAULT_COLOR_MAP: &str = "yellow: quote, Quote\nred: important, Important\ngreen: tip, Follow up\n\
    blue: example, Image\ndefault: quote, Highlight\nnote: note, Note";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub references_folder: String,
    pub attachments_folder: String,
    pub inbox_folder: String,
    pub filename_format: String,
    pub attachment_filename_format: String,
    pub preferred_formats: Vec<String>,
    pub legacy_pdf_property: String,
    pub citekey_pattern: String,
    pub template_path: String,
    pub library_base: String,
    pub authors_as_links: bool,
    pub statuses: Vec<String>,
    pub default_status: String,
    pub clip_status: String,
    pub process_inbox_automatically: bool,
    pub complete_on_property_edit: bool,
    pub url_properties: Vec<String>,
    pub crossref_mailto: String,
    pub property_names: PropertyNames,
    pub export_path: String,
    pub export_format: BibFormat,
    pub export_filter: String,
    pub auto_export: bool,
    pub zotero_import: ImportChoices,
    pub bibliography_import: ImportChoices,
    pub last_import_backup: String,
    pub citation_style: String,
    pub citation_locale: String,
    pub cite_format: CiteFormat,
    pub cite_ask_locator: bool,
    pub annotations_heading: String,
    pub color_map: String,
    pub status_after_extraction: String,
    pub extract_on_pdf_save: bool,
    pub pre_extraction_command: String,
    pub tablet_folder: String,
    pub send_status: String,
    pub return_status: String,
    pub tablet_adopt_unknown: bool,
    pub tablet_sent: BTreeMap<String, SentRecord>,
    #[serde(serialize_with = "choices::whole")]
    pub health_stale_days: f64,
    pub health_stale_statuses: Vec<String>,
    pub app: App,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        let texts = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let text = str::to_string;
        Settings {
            references_folder: text("References"),
            attachments_folder: text("References/attachments"),
            inbox_folder: text("Inbox"),
            filename_format: text("{{citekey}}"),
            attachment_filename_format: text("{{citekey}}"),
            preferred_formats: texts(&DEFAULT_FORMATS),
            legacy_pdf_property: text("pdf"),
            citekey_pattern: text("auth.lower + shorttitle(3, 3) + year"),
            template_path: String::new(),
            library_base: String::new(),
            authors_as_links: true,
            statuses: texts(&["queued", "reading", "reviewing", "processed", "shelved"]),
            default_status: text("queued"),
            clip_status: text("shelved"),
            process_inbox_automatically: true,
            complete_on_property_edit: true,
            url_properties: texts(&["url", "source"]),
            crossref_mailto: String::new(),
            property_names: PropertyNames::default(),
            export_path: text("library.json"),
            export_format: BibFormat::CslJson,
            export_filter: String::new(),
            auto_export: false,
            zotero_import: ImportChoices::default(),
            bibliography_import: ImportChoices::default(),
            last_import_backup: String::new(),
            citation_style: String::new(),
            citation_locale: String::new(),
            cite_format: CiteFormat::Pandoc,
            cite_ask_locator: false,
            annotations_heading: text("## Annotations"),
            color_map: text(DEFAULT_COLOR_MAP),
            status_after_extraction: String::new(),
            extract_on_pdf_save: false,
            pre_extraction_command: String::new(),
            tablet_folder: String::new(),
            send_status: text("reading"),
            return_status: text("reviewing"),
            tablet_adopt_unknown: false,
            tablet_sent: BTreeMap::new(),
            health_stale_days: 365.,
            health_stale_statuses: texts(&["queued", "reading", "reviewing"]),
            app: App::default(),
            extra: Map::new(),
        }
    }
}

impl Settings {
    pub fn from_json(text: &str) -> Result<Settings, LibraryError> {
        read::settings(text, App::default().automations)
    }

    pub fn to_json(&self) -> Result<String, LibraryError> {
        serde_json::to_string_pretty(self).map_err(|e| LibraryError::Invalid(e.to_string()))
    }

    pub fn prop(&self, key: PropertyKey) -> &str {
        self.property_names.get(key)
    }

    pub fn reloaded(&self, text: &str) -> Option<Settings> {
        let mut fresh = read::settings(text, self.app.automations).ok()?;
        fresh.tablet_sent.extend(self.tablet_sent.clone());
        Some(fresh)
    }

    pub fn save(&self, vault: &dyn VaultAccess) -> Result<(), LibraryError> {
        vault.write(&VaultPath::new(SETTINGS_PATH)?, &self.to_json()?)
    }
}

pub fn load(vault: &dyn VaultAccess) -> Result<Settings, LibraryError> {
    let settings = peek(vault)?;
    let (own, plugin) = (VaultPath::new(SETTINGS_PATH)?, VaultPath::new(PLUGIN_SETTINGS_PATH)?);
    if vault.exists(&own) || !vault.exists(&plugin) {
        return Ok(settings);
    }
    match vault.create(&own, settings.to_json()?.as_bytes()) {
        Err(LibraryError::NameTaken(_)) => peek(vault),
        done => done.map(|()| settings),
    }
}

pub fn peek(vault: &dyn VaultAccess) -> Result<Settings, LibraryError> {
    let (own, plugin) = (VaultPath::new(SETTINGS_PATH)?, VaultPath::new(PLUGIN_SETTINGS_PATH)?);
    let folder = VaultPath::new(PLUGIN_FOLDER)?;
    let installed = [&folder, &plugin, &folder.join("manifest.json")?].into_iter().any(|p| vault.exists(p));
    let read_file = |p: &VaultPath| {
        let named = |e: LibraryError| LibraryError::Invalid(format!("{p}: {e}"));
        read::settings(&vault.read(p)?, !installed).map_err(named)
    };
    if vault.exists(&own) {
        return read_file(&own);
    }
    if !vault.exists(&plugin) {
        return Ok(Settings { app: App { automations: !installed, ..App::default() }, ..Settings::default() });
    }
    read_file(&plugin)
}

pub fn setting_path(setting: &str) -> Option<VaultPath> {
    VaultPath::new(trim(setting).trim_start_matches(['/', '\\'])).ok().filter(|p| !p.is_root())
}
