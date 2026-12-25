//! The bibliography file of the vault, written again when the library changes.

use logic::{lang::tr, path::VaultPath};

use crate::{
    bibliography::{BibSource, Bibliography, build_bibliography, parse_filter, render},
    settings::{BibFormat, Settings, setting_path},
    traits::{LibraryError, VaultAccess},
};

/// How long the notes must have been left alone before the file is written again by itself.
pub const AUTO_EXPORT_DELAY_MS: u64 = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct ExportResult {
    pub bibliography: Bibliography,
    pub path: VaultPath,
    pub format: BibFormat,
    /// False when the file already held exactly this.
    pub written: bool,
}

/// Writes the bibliography of the notes, less those the settings filter out, to the file the settings
/// name. A file that would not change is not touched.
pub fn export(
    vault: &dyn VaultAccess,
    settings: &Settings,
    sources: &[BibSource],
) -> Result<ExportResult, LibraryError> {
    let path = setting_path(&settings.export_path).ok_or_else(|| {
        LibraryError::Invalid(
            tr(
                "Set a bibliography file in the Stacks settings first.",
                "Choisissez d'abord un fichier de bibliographie dans les réglages de Stacks.",
            )
            .to_string(),
        )
    })?;
    let filter = parse_filter(&settings.export_filter);
    let bibliography = build_bibliography(sources, &settings.property_names, filter.as_ref());
    let text = render(&bibliography.items, settings.export_format);
    let same = vault.exists(&path) && vault.read(&path).is_ok_and(|old| old == text);
    if !same {
        vault.write(&path, &text)?;
    }
    Ok(ExportResult { bibliography, path, format: settings.export_format, written: !same })
}

/// When to write the file by itself: some time after the last change of a note of the library. The app
/// tells it of changes, and asks from time to time whether the export is due.
#[derive(Clone, Debug, Default)]
pub struct AutoExport {
    due_ms: Option<u64>,
}

impl AutoExport {
    /// A file changed, came or went: each change starts the wait again.
    pub fn changed(&mut self, settings: &Settings, path: &VaultPath, now_ms: u64) {
        let in_library = setting_path(&settings.references_folder).is_some_and(|folder| path.is_in(&folder));
        if settings.auto_export && path.is_note() && in_library {
            self.due_ms = Some(now_ms + AUTO_EXPORT_DELAY_MS);
        }
    }

    /// The export must run now. True once; never if the setting was turned off while it waited.
    pub fn due(&mut self, settings: &Settings, now_ms: u64) -> bool {
        self.due_ms.take_if(|due| *due <= now_ms).is_some() && settings.auto_export
    }

    /// When it is due, in the milliseconds the changes were told with.
    pub fn next_due(&self) -> Option<u64> {
        self.due_ms
    }

    /// Forgets the export that waits: the setting was turned off, or the vault is closing.
    pub fn cancel(&mut self) {
        self.due_ms = None;
    }
}
