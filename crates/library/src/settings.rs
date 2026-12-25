//! The library's settings: `.stacks/library.json`, which this file alone writes. Its schema is that of
//! the plugin's `data.json`, plus one object of the app's own, `app`. The plugin's file is read once, on
//! first run, to copy it, and is never written.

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

/// Every setting, in the order the plugin writes them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub references_folder: String,
    pub attachments_folder: String,
    pub inbox_folder: String,
    pub filename_format: String,
    pub attachment_filename_format: String,
    /// File extensions in order of preference: a source's main file is its attachment in the first it has.
    pub preferred_formats: Vec<String>,
    /// The property earlier versions linked a source's PDF in. Still read, as the first attachment; never
    /// written.
    pub legacy_pdf_property: String,
    pub citekey_pattern: String,
    pub template_path: String,
    /// The `.base` file that shows the library; its folder and properties drive the field mapping.
    pub library_base: String,
    pub authors_as_links: bool,
    /// In reading order.
    pub statuses: Vec<String>,
    pub default_status: String,
    pub clip_status: String,
    pub process_inbox_automatically: bool,
    pub complete_on_property_edit: bool,
    /// The properties of a clipped note that may hold its address.
    pub url_properties: Vec<String>,
    /// Sent to Crossref and Unpaywall as a contact; nothing is sent when empty.
    pub crossref_mailto: String,
    pub property_names: PropertyNames,
    /// The bibliography file, relative to the vault.
    pub export_path: String,
    pub export_format: BibFormat,
    /// "property: value, value" limits the bibliography to the notes that match; empty exports all.
    pub export_filter: String,
    pub auto_export: bool,
    /// The choices of the last Zotero import, so that the next starts from them.
    pub zotero_import: ImportChoices,
    /// The choices of the last import of a bibliography file (CSL-JSON, BibTeX, RIS).
    pub bibliography_import: ImportChoices,
    /// The backup of the last import, to undo it.
    pub last_import_backup: String,
    /// A `.csl` style of the vault; empty for the built-in Chicago author-date.
    pub citation_style: String,
    /// A CSL locale file of the vault; empty for the built-in en-US.
    pub citation_locale: String,
    pub cite_format: CiteFormat,
    /// Ask for a page after a source is picked.
    pub cite_ask_locator: bool,
    pub annotations_heading: String,
    /// Lines of "color: callout, Label".
    pub color_map: String,
    /// The status set once annotations are written, only forward in the list. Empty: unchanged.
    pub status_after_extraction: String,
    pub extract_on_pdf_save: bool,
    /// Run on a PDF before its annotations are read; {in} and {out} stand for file paths.
    pub pre_extraction_command: String,
    /// The folder, outside the vault, a reading app syncs with. Empty: no round trip.
    pub tablet_folder: String,
    /// The status that sends a PDF to the tablet folder. Empty: only the command sends.
    pub send_status: String,
    /// The status set when a PDF comes back changed. Empty: unchanged.
    pub return_status: String,
    /// Also bring back PDFs Stacks did not send, matched by file name.
    pub tablet_adopt_unknown: bool,
    /// What was sent to the tablet folder, by file name there.
    pub tablet_sent: BTreeMap<String, SentRecord>,
    /// Report a source that keeps a watched status for more days than this; 0 for never.
    #[serde(serialize_with = "choices::whole")]
    pub health_stale_days: f64,
    /// The statuses that check watches; empty for every one.
    pub health_stale_statuses: Vec<String>,
    /// What only the app has.
    pub app: App,
    /// Settings of another version, kept as they are.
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
    /// The settings of a file: what it leaves out, or holds in a shape that cannot be used, takes its
    /// default, field by field. An error when the text is not a JSON object, so that a file half written
    /// never passes for one that asks for every default.
    pub fn from_json(text: &str) -> Result<Settings, LibraryError> {
        read::settings(text, App::default().automations)
    }

    /// As the plugin writes its own file: two spaces of indent, no line end after the last brace.
    pub fn to_json(&self) -> Result<String, LibraryError> {
        serde_json::to_string_pretty(self).map_err(|e| LibraryError::Invalid(e.to_string()))
    }

    /// The property that holds a field.
    pub fn prop(&self, key: PropertyKey) -> &str {
        self.property_names.get(key)
    }

    /// The settings read again after the file changed on disk (a sync service, git, a hand). The disk
    /// wins, but for the tablet's records: they are about this device's own folder and none is ever
    /// deleted, so its records stay and those only on disk are added. `None` when the file is not a
    /// settings object; the change is then ignored.
    pub fn reloaded(&self, text: &str) -> Option<Settings> {
        let mut fresh = read::settings(text, self.app.automations).ok()?;
        fresh.tablet_sent.extend(self.tablet_sent.clone());
        Some(fresh)
    }

    /// Writes `.stacks/library.json`.
    pub fn save(&self, vault: &dyn VaultAccess) -> Result<(), LibraryError> {
        vault.write(&VaultPath::new(SETTINGS_PATH)?, &self.to_json()?)
    }
}

/// The settings of a vault. On first run the plugin's are copied, if it has any; without them nothing is
/// written until a setting changes. A file that cannot be read is an error, and is left as it is.
///
/// The app's automations start off where the plugin is installed: both would act on the same files.
pub fn load(vault: &dyn VaultAccess) -> Result<Settings, LibraryError> {
    let settings = peek(vault)?;
    let (own, plugin) = (VaultPath::new(SETTINGS_PATH)?, VaultPath::new(PLUGIN_SETTINGS_PATH)?);
    if vault.exists(&own) || !vault.exists(&plugin) {
        return Ok(settings);
    }
    match vault.create(&own, settings.to_json()?.as_bytes()) {
        // Another device's copy arrived in between: it wins.
        Err(LibraryError::NameTaken(_)) => peek(vault),
        done => done.map(|()| settings),
    }
}

/// What `load` gives, with nothing written: for a program that may only read the vault.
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

/// The path a setting names, tidied; `None` when it is empty, or is not a path of the vault.
pub fn setting_path(setting: &str) -> Option<VaultPath> {
    VaultPath::new(trim(setting).trim_start_matches(['/', '\\'])).ok().filter(|p| !p.is_root())
}
