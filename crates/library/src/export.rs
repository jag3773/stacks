use logic::{lang::tr, path::VaultPath};

use crate::{
    bibliography::{BibSource, Bibliography, build_bibliography, parse_filter, render},
    roundtrip::sha256,
    settings::{BibFormat, Settings, setting_path},
    traits::{LibraryError, VaultAccess},
};

pub const AUTO_EXPORT_DELAY_MS: u64 = 5000;

#[derive(Clone, Debug, PartialEq)]
pub struct ExportResult {
    pub bibliography: Bibliography,
    pub path: VaultPath,
    pub format: BibFormat,
    pub outcome: Outcome,
}

impl ExportResult {
    pub fn is_own(&self) -> bool {
        match self.outcome {
            Outcome::Written => true,
            Outcome::Same => !self.bibliography.items.is_empty(),
            Outcome::Foreign(_) => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: VaultPath,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Written,
    Same,
    Foreign(Found),
}

pub fn export(
    vault: &dyn VaultAccess,
    settings: &Settings,
    sources: &[BibSource],
    agreed: Option<&Found>,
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
    let old = if vault.exists(&path) { Some(vault.read_bytes(&path)?) } else { None };
    let outcome = match &old {
        Some(old) if old == text.as_bytes() => Outcome::Same,
        Some(old) => {
            let found = Found { path: path.clone(), sha256: sha256(old) };
            if settings.app.exported == path.as_str() || agreed == Some(&found) {
                vault.replace(&path, old, text.as_bytes()).map(|()| Outcome::Written)?
            } else {
                Outcome::Foreign(found)
            }
        }
        None => vault.create(&path, text.as_bytes()).map(|()| Outcome::Written)?,
    };
    Ok(ExportResult { bibliography, path, format: settings.export_format, outcome })
}

#[derive(Clone, Debug, Default)]
pub struct AutoExport {
    due_ms: Option<u64>,
}

impl AutoExport {
    pub fn changed(&mut self, settings: &Settings, path: &VaultPath, now_ms: u64) {
        let in_library = setting_path(&settings.references_folder).is_some_and(|folder| path.is_in(&folder));
        if settings.auto_export && path.is_note() && in_library {
            self.due_ms = Some(now_ms + AUTO_EXPORT_DELAY_MS);
        }
    }

    pub fn due(&mut self, settings: &Settings, now_ms: u64) -> bool {
        self.due_ms.take_if(|due| *due <= now_ms).is_some() && settings.auto_export
    }

    pub fn next_due(&self) -> Option<u64> {
        self.due_ms
    }

    pub fn cancel(&mut self) {
        self.due_ms = None;
    }
}
