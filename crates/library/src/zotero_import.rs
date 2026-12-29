//! Carrying out an import: the preview, the notes, the report, the undo. A Better BibTeX JSON export is
//! planned here, the other formats in `file_import`; all the rest is the same for every format.
//!
//! What will be written is worked out in full, and saved with the original of every note, before the first
//! change (`importers::undo`). So whatever stops an import, a full disk or a kill, `undo` puts back every byte.
//!
//! This module owns the backups in `.stacks/backups` and writes the setting `lastImportBackup`.

mod apply;
mod files;
mod prepare;
mod report;
mod undo;

use logic::{
    lang::{quoted, tr},
    path::VaultPath,
};

pub use apply::{Imported, Run, apply};
pub use prepare::Left;
pub use report::{Done, import_report_markdown};
pub use undo::{Undone, undo};

use crate::{
    importers::{
        detect::{Format, format_of},
        plan::{ImportOptions, ImportPlan, VaultNote, plan_import},
    },
    js::trim,
    library::Library,
    settings::ImportChoices,
    traits::LibraryError,
};
pub(crate) use files::{Files, file_name};

/// Where the backups of the imports are.
pub const BACKUP_FOLDER: &str = ".stacks/backups";

/// What an import would do. The names of the file's collections are in `plan.report.collections`.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    pub format: Format,
    pub plan: ImportPlan,
}

/// Reads the Better BibTeX JSON export of `choices.export_path` and decides everything. Nothing is written.
pub fn plan(library: &Library, choices: &ImportChoices) -> Result<Preview, LibraryError> {
    let (file, bytes) = read_file(library, &choices.export_path)?;
    plan_outside(library, file.as_str(), &bytes, choices)
}

/// The same for an export that is not in the vault, read by the caller.
pub fn plan_outside(
    library: &Library,
    name: &str,
    bytes: &[u8],
    choices: &ImportChoices,
) -> Result<Preview, LibraryError> {
    let refused = |next: &str| {
        let what = tr("isn't a Better BibTeX JSON export.", "n'est pas un export Better BibTeX JSON.");
        Err(LibraryError::Invalid(format!("{name} {what} {next}")))
    };
    match format_of(bytes, name) {
        Some(Format::Bibtex | Format::Ris) => refused(tr(
            "Use Import bibliography file, which reads it.",
            "Utilisez l'import d'un fichier de bibliographie, qui le lit.",
        )),
        None => refused(tr(
            "In Zotero, choose that format when you export.",
            "Dans Zotero, choisissez ce format à l'export.",
        )),
        // Zotero's paths are those of the computer it ran on: only the names can be found in the vault.
        Some(Format::Zotero | Format::CslJson) => {
            plan_file(library, Format::Zotero, name, bytes, choices, &|files, path| files.named(file_name(path)))
        }
    }
}

/// The file of the vault at a path the user gave, and what it holds. Without one, the button of the window that takes
/// a file from anywhere is named.
pub(crate) fn read_file(library: &Library, path: &str) -> Result<(VaultPath, Vec<u8>), LibraryError> {
    let none = || {
        LibraryError::Invalid(format!(
            "{} {path} {}. {} {}",
            tr("No file at", "Aucun fichier à"),
            tr("in your vault", "dans votre coffre"),
            quoted(tr("Choose a file…", "Choisir un fichier…")),
            tr("takes one from any folder.", "en prend un dans n'importe quel dossier.")
        ))
    };
    let file = VaultPath::new(trim(path)).ok().filter(|file| !file.is_root()).ok_or_else(none)?;
    match library.vault().read_bytes(&file) {
        Err(LibraryError::NotFound(_)) => Err(none()),
        read => Ok((file, read?)),
    }
}

/// The plan of a file whose format is known. `find` looks for an attachment by what the file calls it.
pub(crate) fn plan_file(
    library: &Library,
    format: Format,
    file: &str,
    bytes: &[u8],
    choices: &ImportChoices,
    find: &dyn Fn(&Files, &str) -> Option<VaultPath>,
) -> Result<Preview, LibraryError> {
    let importer = format.importer();
    let parsed = importer.parse(bytes).map_err(|e| LibraryError::Invalid(format!("{file}: {e}")))?;
    let (files, settings) = (Files::of(library)?, library.settings());
    let options = ImportOptions { settings: &settings, choices, find_attachment: &|path| find(&files, path) };
    let plan = plan_import(importer, parsed, &vault_notes(library)?, &options)?;
    Ok(Preview { format, plan })
}

/// Every reference note, those whose properties are broken included.
fn vault_notes(library: &Library) -> Result<Vec<VaultNote>, LibraryError> {
    let read = |path: VaultPath| match library.vault().read(&path) {
        Ok(text) => Some(Ok(VaultNote::read(path, &text))),
        // Not text: its name is known, so that no new note takes it, and `prepare` says why it is left.
        Err(LibraryError::Invalid(_)) => Some(Ok(VaultNote::read(path, ""))),
        Err(LibraryError::NotFound(_)) => None,
        Err(e) => Some(Err(e)),
    };
    library.reference_files()?.into_iter().filter_map(read).collect()
}
